package app

import (
	"context"
	"errors"
	"fmt"
	"strings"
	"time"

	"github.com/google/uuid"
	"github.com/shopspring/decimal"

	"github.com/1ncarnati0n/PBai_backEnd/internal/analytics"
	"github.com/1ncarnati0n/PBai_backEnd/internal/domain"
)

const maxAlerts = 100

type AlertStore interface {
	AddAlert(ctx context.Context, a domain.Alert) error // nothing when one is open for the same thing
	OpenAlerts(ctx context.Context) ([]domain.Alert, error)
	RecentAlerts(ctx context.Context, limit int) ([]domain.Alert, error)
	UnreadAlerts(ctx context.Context) (int64, error)
	CloseAlert(ctx context.Context, id string, at time.Time) error
	ReadAlert(ctx context.Context, id string, at time.Time) error
}

type AlertsView struct {
	Alerts []domain.Alert `json:"alerts" doc:"Open ones first, then the newest; at most 100"`
	Unread int64          `json:"unread"`
}

// Alerts watches the stored records and tells each thing once: an alert stays
// open until the thing is clearly over, and nothing new is said meanwhile.
type Alerts struct {
	store      AlertStore
	portfolio  *Portfolio
	targets    *Targets
	principles *Principles
	risk       *Risk
	now        func() time.Time
	newID      func() string
}

func NewAlerts(s AlertStore, p *Portfolio, t *Targets, r *Principles, k *Risk) *Alerts {
	return &Alerts{store: s, portfolio: p, targets: t, principles: r, risk: k,
		now: time.Now, newID: func() string { return uuid.Must(uuid.NewV7()).String() }}
}

func (s *Alerts) List(ctx context.Context) (AlertsView, error) {
	list, err := s.store.RecentAlerts(ctx, maxAlerts)
	if err != nil {
		return AlertsView{}, err
	}
	n, err := s.store.UnreadAlerts(ctx)
	return AlertsView{Alerts: list, Unread: n}, err
}

// Read marks the given alerts as read. An unknown id is ignored.
func (s *Alerts) Read(ctx context.Context, ids []string) (AlertsView, error) {
	for _, id := range ids {
		if err := s.store.ReadAlert(ctx, id, s.now().UTC()); err != nil {
			return AlertsView{}, err
		}
	}
	return s.List(ctx)
}

// Captured says how the daily record went, once it has stopped trying.
func (s *Alerts) Captured(ctx context.Context, run CaptureRun) error {
	f := findings{}
	if run.State != "ok" {
		what := "매일 자동 기록을 하지 못했습니다"
		if run.State == "incomplete" {
			what = "매일 자동 기록에 빠진 자료가 있습니다"
		}
		f[""] = finding{fires: true, message: what + ": " + strings.ReplaceAll(run.Detail, "\n", " · ")}
	}
	return s.settle(ctx, "", domain.AlertCapture, f)
}

// Check compares the account's newest record with the user's own rules. A rule
// that cannot be judged now neither opens nor closes anything. The first error
// is returned after the other rules have been checked.
func (s *Alerts) Check(ctx context.Context, accountID string) error {
	p, err := s.portfolio.Latest(ctx, accountID)
	if err != nil {
		return err
	}
	var errs []error
	settle := func(account string, k domain.AlertKind, f findings) {
		errs = append(errs, s.settle(ctx, account, k, f))
	}
	// Partial totals, or a rate that was assumed, would raise false alarms.
	if p.Gates.PeriodChange.State == Allowed {
		// A whole record since then, such as by the user, makes up for a failed one.
		open, err := s.store.OpenAlerts(ctx)
		if err != nil {
			return err
		}
		for _, a := range open {
			if a.Kind == domain.AlertCapture && a.OpenedAt.Before(p.AsOf) {
				errs = append(errs, s.store.CloseAlert(ctx, a.ID, s.now().UTC()))
			}
		}
		if t, err := s.targets.Get(ctx, accountID); err != nil {
			errs = append(errs, err)
		} else if t.Version == 0 || t.Decision.State != Withheld {
			settle(accountID, domain.AlertDrift, drifted(t))
		}
		if p.Concentration.State != analytics.LimitsWithheld {
			settle(accountID, domain.AlertConcentration, concentrated(p))
		}
		a, err := s.principles.with(ctx, decimal.Zero)
		if err != nil {
			errs = append(errs, err)
		} else if c := a.RiskCap; c != nil {
			f := findings{}
			f.add("", c.Over, !c.RiskyPct.GreaterThan(c.CapPct.Mul(nearly)),
				fmt.Sprintf("위험자산이 금융자산의 %s%%로, 투자 원칙의 상한 %s%%를 넘었습니다", c.RiskyPct, c.CapPct))
			settle("", domain.AlertRiskCap, f)
		}
	}
	r, err := s.risk.Get(ctx, accountID)
	if err != nil {
		errs = append(errs, err)
	} else if r.Risk != nil {
		limit, err := s.principles.drawdownAlert(ctx)
		if err != nil {
			return errors.Join(append(errs, err)...)
		}
		fall := r.Risk.DrawdownPct.Neg()
		f := findings{}
		f.add("", !fall.LessThan(limit), fall.LessThan(limit.Mul(decimal.New(75, -2))),
			fmt.Sprintf("계좌가 가장 높았던 %s보다 %s%% 내렸습니다 (알림 기준 %s%%, 입출금은 뺀 값)", r.Risk.PeakDate, fall, limit))
		settle(accountID, domain.AlertDrawdown, f)
	}
	return errors.Join(errs...)
}

// nearly: a thing is over only once it is this far inside its limit, so that
// one hovering at the limit is not told again and again.
var nearly = decimal.New(95, -2)

// finding is one thing worth telling, by subject. One that no longer fires but
// is still close to its limit keeps an open alert open and opens none.
type finding struct {
	fires   bool
	message string
}

type findings map[string]finding

func (f findings) add(subject string, fires, over bool, message string) {
	if fires || !over {
		f[subject] = finding{fires, message}
	}
}

func drifted(t TargetsView) findings {
	f := findings{}
	for _, l := range t.Lines {
		name := l.Label
		if l.ID == domain.TargetCash {
			name = "현금"
		}
		band := t.Targets.BandPct
		f.add(l.ID, l.State != analytics.DriftWithin, !l.DriftPct.Abs().GreaterThan(band.Mul(decimal.New(8, -1))),
			fmt.Sprintf("%s: 목표 %s%%, 지금 %s%% (허용 폭 %s%%p)", name, l.TargetPct, l.CurrentPct, band))
	}
	return f
}

func concentrated(p PortfolioView) findings {
	c, f := p.Concentration, findings{}
	limits := map[string]decimal.Decimal{}
	for _, l := range c.Limits {
		limits[l.Underlying] = l.MaxPct
	}
	for _, g := range p.Underlyings.Groups {
		limit, own := limits[g.ID]
		if !own && c.Default != nil {
			limit, own = *c.Default, true
		}
		switch {
		case !own:
		case g.GrossPct == nil: // not known: leave things as they are
			f[g.ID] = finding{}
		default:
			f.add(g.ID, g.GrossPct.GreaterThan(limit), !g.GrossPct.GreaterThan(limit.Mul(nearly)),
				fmt.Sprintf("%s: 노출 %s%%, 정해 둔 한도 %s%%", g.Label, g.GrossPct, limit))
		}
	}
	return f
}

// settle opens what fires and closes the open alerts of this kind that are over.
func (s *Alerts) settle(ctx context.Context, account string, k domain.AlertKind, f findings) error {
	open, err := s.store.OpenAlerts(ctx)
	if err != nil {
		return err
	}
	for _, a := range open {
		if a.AccountID != account || a.Kind != k {
			continue
		}
		if _, on := f[a.Subject]; !on {
			if err := s.store.CloseAlert(ctx, a.ID, s.now().UTC()); err != nil {
				return err
			}
		}
		delete(f, a.Subject)
	}
	for subject, x := range f {
		if !x.fires {
			continue
		}
		a := domain.Alert{ID: s.newID(), AccountID: account, Kind: k, Subject: subject, Message: x.message, OpenedAt: s.now().UTC()}
		if err := s.store.AddAlert(ctx, a); err != nil {
			return err
		}
	}
	return nil
}
