package app

import (
	"context"
	"errors"
	"fmt"
	"strings"
	"time"

	"github.com/shopspring/decimal"

	"github.com/1ncarnati0n/PBai_backEnd/internal/analytics"
	"github.com/1ncarnati0n/PBai_backEnd/internal/classify"
	"github.com/1ncarnati0n/PBai_backEnd/internal/domain"
)

type TargetsStore interface {
	CoolingStore
	AddTargets(ctx context.Context, r domain.TargetsRevision) error
	LatestTargets(ctx context.Context, accountID string) (domain.TargetsRevision, error)
}

type TargetsView struct {
	AccountID string                `json:"accountId"`
	Version   int64                 `json:"version" doc:"0 when nothing is saved yet"`
	SavedAt   *time.Time            `json:"savedAt" nullable:"true"`
	Targets   *domain.Targets       `json:"targets,omitempty" doc:"Absent before the first save"`
	AsOf      time.Time             `json:"asOf" doc:"When the account was read"`
	Decision  Decision              `json:"decision" doc:"withheld: lines is empty and reason says what is missing"`
	Lines     []analytics.DriftLine `json:"lines"`
	Cap       TargetCap             `json:"cap"`
}

// TargetCap holds the targets against the cap from the user's principles.
type TargetCap struct {
	Decision       Decision         `json:"decision" doc:"withheld: the cap is not known, so nothing was checked"`
	CapPct         *decimal.Decimal `json:"capPct" nullable:"true" doc:"Largest share of all financial assets that may be risky"`
	TargetRiskyPct *decimal.Decimal `json:"targetRiskyPct" nullable:"true" doc:"That share once this account is at its targets, other accounts as they are"`
	Over           bool             `json:"over"`
}

type ContributionView struct {
	AsOf         time.Time               `json:"asOf" doc:"When the account was read"`
	AmountKRW    decimal.Decimal         `json:"amountKrw"`
	Source       string                  `json:"source" enum:"deposit,cash"`
	Decision     Decision                `json:"decision" doc:"withheld: contribution is absent"`
	CapDecision  Decision                `json:"capDecision" doc:"withheld: the split was not held to the cap on risky assets, because it is not known"`
	Contribution *analytics.Contribution `json:"contribution,omitempty" doc:"Absent when withheld"`
}

const (
	FromDeposit = "deposit" // new money, not in the snapshot yet
	FromCash    = "cash"    // already in the account's cash
)

// Targets keeps an account's target weights and says how far it is from them.
type Targets struct {
	store      TargetsStore
	portfolio  *Portfolio
	principles *Principles
	now        func() time.Time
}

func NewTargets(s TargetsStore, p *Portfolio, r *Principles) *Targets {
	return &Targets{store: s, portfolio: p, principles: r, now: time.Now}
}

// Get reads stored data only.
func (s *Targets) Get(ctx context.Context, accountID string) (TargetsView, error) {
	p, rev, err := s.read(ctx, accountID)
	if err != nil {
		return TargetsView{}, err
	}
	return s.view(ctx, p, rev)
}

// Save adds a version on top of base. Targets above the cap on risky assets are refused until confirmed.
func (s *Targets) Save(ctx context.Context, accountID string, base int64, t domain.Targets, confirmed bool) (TargetsView, error) {
	p, latest, err := s.read(ctx, accountID)
	if err != nil {
		return TargetsView{}, err
	}
	if err := s.check(ctx, p, t); err != nil {
		return TargetsView{}, err
	}
	if base != latest.Version {
		return TargetsView{}, ErrConflict
	}
	rev := domain.TargetsRevision{AccountID: accountID, Version: base + 1, SavedAt: s.now().UTC(), Targets: t}
	v, err := s.view(ctx, p, rev)
	if err != nil {
		return TargetsView{}, err
	}
	if v.Cap.Over && !confirmed {
		return TargetsView{}, fmt.Errorf("%w: 이 목표대로면 위험자산이 금융자산의 %s%%로, 투자 원칙의 상한 %s%%를 넘습니다", ErrNeedsConfirmation, v.Cap.TargetRiskyPct, v.Cap.CapPct)
	}
	if next := invested(t); latest.Version > 0 && next.GreaterThan(invested(latest.Targets)) {
		if err := cool(ctx, s.store, s.now(), "targets:"+accountID, &next); err != nil {
			return TargetsView{}, err
		}
	}
	return v, s.store.AddTargets(ctx, rev)
}

// Contribute splits amount over what is short of its target. It saves nothing.
func (s *Targets) Contribute(ctx context.Context, accountID string, amount decimal.Decimal, source string) (ContributionView, error) {
	if !amount.IsPositive() || amount.GreaterThan(maxKRW) || !amount.IsInteger() {
		return ContributionView{}, fmt.Errorf("%w: 금액은 1원 이상의 원 단위여야 합니다", ErrInvalid)
	}
	if source != FromDeposit && source != FromCash {
		return ContributionView{}, fmt.Errorf("%w: 돈의 출처를 알 수 없습니다", ErrInvalid)
	}
	p, rev, err := s.read(ctx, accountID)
	if err != nil {
		return ContributionView{}, err
	}
	v := ContributionView{AsOf: p.AsOf, AmountKRW: amount, Source: source, Decision: p.Gates.ContributionGuidance}
	deposit := amount
	if source == FromCash {
		deposit = decimal.Zero
	}
	held, err := s.principles.with(ctx, deposit)
	if err != nil {
		return v, err
	}
	v.CapDecision = held.Decision
	if rev.Version == 0 {
		v.Decision = noTargets
	}
	if v.Decision.State == Withheld {
		return v, nil
	}
	if source == FromCash && amount.GreaterThan(*p.TotalCashKRW) {
		return v, fmt.Errorf("%w: 계좌의 현금 %s원보다 많습니다", ErrInvalid, p.TotalCashKRW.Floor())
	}
	var room *decimal.Decimal
	if held.RiskCap != nil {
		r := held.RiskCap.CapKRW.Sub(held.RiskCap.RiskyKRW)
		room = &r
	}
	lines := analytics.ComputeDrift(rev.Targets, p.Underlyings, *p.TotalCashKRW, p.TotalKRW)
	c := analytics.SplitContribution(lines, p.TotalKRW, amount, source == FromCash, room)
	v.Contribution = &c
	return v, nil
}

var noTargets = Decision{State: Withheld, Reason: "목표 비중을 먼저 정하세요"}

// read returns the newest snapshot and targets; version 0 when none are saved.
func (s *Targets) read(ctx context.Context, accountID string) (PortfolioView, domain.TargetsRevision, error) {
	p, err := s.portfolio.Latest(ctx, accountID)
	if err != nil {
		return p, domain.TargetsRevision{}, err
	}
	rev, err := s.store.LatestTargets(ctx, accountID)
	if errors.Is(err, ErrNotFound) {
		err = nil
	}
	return p, rev, err
}

func (s *Targets) view(ctx context.Context, p PortfolioView, rev domain.TargetsRevision) (TargetsView, error) {
	v := TargetsView{AccountID: p.AccountID, Version: rev.Version, AsOf: p.AsOf, Decision: p.Gates.RuleWarnings, Lines: []analytics.DriftLine{}}
	if rev.Version == 0 {
		v.Decision, v.Cap.Decision = noTargets, noTargets
		return v, nil
	}
	v.SavedAt, v.Targets = &rev.SavedAt, &rev.Targets
	if v.Decision.State != Withheld && !p.TotalKRW.IsPositive() {
		v.Decision = Decision{State: Withheld, Reason: "계좌가 비어 있어 비중을 계산할 수 없습니다"}
	}
	if v.Decision.State != Withheld {
		v.Lines = analytics.ComputeDrift(rev.Targets, p.Underlyings, *p.TotalCashKRW, p.TotalKRW)
	}

	a, err := s.principles.with(ctx, decimal.Zero)
	if err != nil {
		return v, err
	}
	v.Cap.Decision = a.Decision
	if c := a.RiskCap; c != nil {
		// Every other account stays as it is; this one moves to its targets.
		risky := c.RiskyKRW
		for _, h := range p.Holdings {
			risky = risky.Sub(h.EvaluationKRW)
		}
		risky = risky.Add(p.TotalKRW.Mul(invested(rev.Targets)).Div(decimal.NewFromInt(100)))
		share := risky.Mul(decimal.NewFromInt(100)).Div(c.AssetsKRW)
		shown := share.Round(2)
		v.Cap.CapPct, v.Cap.TargetRiskyPct, v.Cap.Over = &c.CapPct, &shown, share.GreaterThan(c.CapPct)
	}
	return v, nil
}

// invested is the share the targets put into anything but cash.
func invested(t domain.Targets) decimal.Decimal {
	pct := decimal.NewFromInt(100)
	for _, l := range t.Lines {
		if l.ID == domain.TargetCash {
			pct = pct.Sub(l.Pct)
		}
	}
	return pct
}

func (s *Targets) check(ctx context.Context, p PortfolioView, t domain.Targets) error {
	invalid := func(format string, a ...any) error {
		return fmt.Errorf("%w: "+format, append([]any{ErrInvalid}, a...)...)
	}
	if !t.BandPct.IsPositive() || t.BandPct.GreaterThan(decimal.NewFromInt(50)) {
		return invalid("허용 폭은 0보다 크고 50 이하인 퍼센트포인트여야 합니다")
	}
	joined, err := s.joined(ctx, p)
	if err != nil {
		return err
	}
	seen, sum := map[string]bool{}, decimal.Zero
	for _, l := range t.Lines {
		if l.ID != domain.TargetCash && !classify.ValidUnderlying(l.ID) {
			return invalid("기초자산 %q을(를) 알 수 없습니다", l.ID)
		}
		if seen[l.ID] {
			return invalid("%s이(가) 두 번 들어 있습니다", l.ID)
		}
		seen[l.ID] = true
		if to := joined(l.ID); to != l.ID {
			return invalid("%s은(는) %s 묶음에 들어 있습니다. 묶음에 비중을 정하세요", l.ID, to)
		}
		if l.Pct.IsNegative() {
			return invalid("비중은 0%% 이상이어야 합니다")
		}
		sum = sum.Add(l.Pct)
	}
	if !sum.Equal(decimal.NewFromInt(100)) {
		return invalid("비중의 합이 100%%여야 합니다. 지금은 %s%%입니다", sum)
	}
	return nil
}

// joined returns a function from an id to the group it belongs to. A target on
// a member would never be met, because its value counts toward the group.
func (s *Targets) joined(ctx context.Context, p PortfolioView) (func(string) string, error) {
	saved, err := s.portfolio.store.Underlyings(ctx)
	if err != nil {
		return nil, err
	}
	to := map[string]string{}
	for _, u := range saved {
		if classify.ValidUnderlying(u.Underlying) {
			to[classify.KeyOf(u.Market, u.Code).ID()] = u.Underlying
		}
	}
	for _, g := range p.Underlyings.Groups {
		for _, m := range g.Members {
			to[classify.KeyOf(m.Market, m.Code).ID()] = g.ID
		}
	}
	return func(id string) string {
		if g, ok := to[id]; ok {
			return g
		}
		if market, code, ok := strings.Cut(id, ":"); ok {
			g, _ := classify.Underlying(classify.KeyOf(domain.Market(market), code), "")
			return g
		}
		return id
	}, nil
}
