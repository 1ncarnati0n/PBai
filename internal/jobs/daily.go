// Package jobs runs what the server does without being asked (ARCHITECTURE
// §3). Like the REST handlers it only calls app, so the same single-flight and
// the same quality gate apply.
package jobs

import (
	"context"
	"errors"
	"fmt"
	"log/slog"
	"sync"
	"time"

	"github.com/1ncarnati0n/PBai_backEnd/internal/app"
	"github.com/1ncarnati0n/PBai_backEnd/internal/domain"
)

const (
	attempts  = 3
	retryWait = 10 * time.Minute
	// poll: the wall clock is checked again this often, because a timer does
	// not count the time a machine spends asleep.
	poll = time.Minute
)

// Portfolio is the part of app.Portfolio the job uses.
type Portfolio interface {
	Accounts(ctx context.Context) ([]domain.Account, error)
	Latest(ctx context.Context, accountID string) (app.PortfolioView, error)
	Capture(ctx context.Context, accountID string) (app.PortfolioView, error)
}

// DailyCapture records every account once a day at a fixed Korean time, so
// that a day the user did not refresh can still be compared. It only reads.
type DailyCapture struct {
	p            Portfolio
	hour, minute int
	zone         *time.Location
	log          *slog.Logger

	mu   sync.Mutex
	last *app.CaptureRun

	// Done is told how a run went once it has stopped trying; nil is allowed.
	Done func(ctx context.Context, run app.CaptureRun)
}

func NewDailyCapture(p Portfolio, hour, minute int, log *slog.Logger) (*DailyCapture, error) {
	zone, err := domain.MarketKR.Zone()
	if err != nil {
		return nil, err
	}
	return &DailyCapture{p: p, hour: hour, minute: minute, zone: zone, log: log}, nil
}

// due is the latest scheduled moment at or before now.
func (j *DailyCapture) due(now time.Time) time.Time {
	n := now.In(j.zone)
	t := time.Date(n.Year(), n.Month(), n.Day(), j.hour, j.minute, 0, 0, j.zone)
	if t.After(n) {
		t = t.AddDate(0, 0, -1)
	}
	return t
}

func (j *DailyCapture) Status() app.DailyCaptureStatus {
	j.mu.Lock()
	defer j.mu.Unlock()
	next := j.due(time.Now()).AddDate(0, 0, 1).UTC()
	return app.DailyCaptureStatus{Enabled: true, At: fmt.Sprintf("%02d:%02d", j.hour, j.minute), TimeZone: j.zone.String(), Next: &next, Last: j.last}
}

// Run blocks until ctx ends. A moment missed while the server was off or the
// machine asleep is made up when it is still the same Korean day; an older one
// is left empty, since a later reading cannot stand for that day.
func (j *DailyCapture) Run(ctx context.Context) {
	var handled time.Time
	for {
		now := time.Now().Round(0) // wall clock only
		if t := j.due(now); t.After(handled) {
			if n := now.In(j.zone); t.YearDay() == n.YearDay() && t.Year() == n.Year() {
				j.record(ctx, t)
			}
			handled = t
		}
		wait := min(poll, j.due(time.Now()).AddDate(0, 0, 1).Sub(time.Now().Round(0)))
		select {
		case <-ctx.Done():
			return
		case <-time.After(wait):
		}
	}
}

// record tries until every account has a complete snapshot taken at or after t.
func (j *DailyCapture) record(ctx context.Context, t time.Time) {
	for n := 1; ; n++ {
		state, detail, err := j.capture(ctx, t)
		if ctx.Err() != nil {
			return
		}
		run := app.CaptureRun{At: time.Now().UTC(), State: state, Detail: detail, Attempts: n}
		j.mu.Lock()
		j.last = &run
		j.mu.Unlock()
		if state == "ok" {
			j.log.Info("daily capture done", "attempts", n)
			j.done(ctx, run)
			return
		}
		j.log.Warn("daily capture not complete", "state", state, "attempt", n, "of", attempts, "detail", detail, "err", err)
		if n == attempts {
			j.done(ctx, run)
			return
		}
		select {
		case <-ctx.Done():
			return
		case <-time.After(retryWait):
		}
	}
}

func (j *DailyCapture) done(ctx context.Context, run app.CaptureRun) {
	if j.Done != nil {
		j.Done(ctx, run)
	}
}

func (j *DailyCapture) capture(ctx context.Context, t time.Time) (state, detail string, cause error) {
	accounts, err := j.p.Accounts(ctx)
	if err == nil && len(accounts) == 0 {
		err = app.ErrUnavailable
	}
	if err != nil {
		return "failed", reason(err), err
	}
	complete := func(v app.PortfolioView) bool { return v.Gates.PeriodChange.State == app.Allowed }
	state = "ok"
	for _, a := range accounts {
		// Already recorded: by an earlier attempt, or by the user after t.
		if v, err := j.p.Latest(ctx, a.ID); err == nil && !v.AsOf.Before(t) && complete(v) {
			continue
		}
		v, err := j.p.Capture(ctx, a.ID)
		switch {
		case err != nil:
			state, detail, cause = "failed", reason(err), err
		case !complete(v) && state == "ok":
			state, detail = "incomplete", v.Gates.PeriodChange.Reason
		}
	}
	return state, detail, cause
}

// reason is safe to show: provider text may carry account numbers.
func reason(err error) string {
	var limited *app.RateLimitError
	if errors.As(err, &limited) {
		return limited.Error()
	}
	for _, known := range []error{app.ErrUnavailable, app.ErrUpstreamForbidden, app.ErrUpstreamCredentials, app.ErrUpstream} {
		if errors.Is(err, known) {
			return known.Error()
		}
	}
	return "계좌를 읽지 못했습니다. 서버 로그를 확인하세요"
}
