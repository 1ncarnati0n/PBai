package app

import (
	"context"
	"errors"
	"strings"
	"testing"
	"time"

	"github.com/shopspring/decimal"

	"github.com/1ncarnati0n/PBai_backEnd/internal/domain"
	"github.com/1ncarnati0n/PBai_backEnd/internal/marketdata/mock"
	"github.com/1ncarnati0n/PBai_backEnd/internal/storage/sqlite"
)

// falling scales what the holdings are worth.
type falling struct {
	*mock.Provider
	worth string
}

func (f *falling) Read(ctx context.Context, ref string) (domain.Snapshot, error) {
	s, err := f.Provider.Read(ctx, ref)
	for i := range s.Holdings {
		s.Holdings[i].Evaluation = s.Holdings[i].Evaluation.Mul(decimal.RequireFromString(f.worth))
	}
	return s, err
}

type watched struct {
	*Alerts
	t      *testing.T
	market *falling
	clock  time.Time
	id     string
}

func newWatched(t *testing.T) *watched {
	t.Helper()
	m := mock.New()
	w := &watched{t: t, market: &falling{m, "1"}, clock: time.Date(2026, 12, 1, 3, 0, 0, 0, time.UTC)}
	now := func() time.Time { return w.clock }
	port, _, id := newService(t, m)
	port.provider, port.now, w.id = w.market, now, id
	store := port.store.(*sqlite.Store)
	r := NewPrinciples(store, port)
	l := NewLedger(m, port, NewSecurities(m, m, store))
	k := NewTargets(store, port, r)
	r.now, l.now, k.now = now, now, now
	w.Alerts = NewAlerts(store, port, k, r, NewRisk(l))
	w.now = now
	return w
}

// day records the account a day later at the given worth and checks the rules.
func (w *watched) day(worth string) {
	w.t.Helper()
	w.clock, w.market.worth = w.clock.AddDate(0, 0, 1), worth
	must(w.t)(w.portfolio.Capture(ctx, w.id))
	w.check()
}

func (w *watched) check() {
	w.t.Helper()
	if err := w.Check(ctx, w.id); err != nil {
		w.t.Fatal(err)
	}
}

// list counts alerts of a kind: all of them, and the open ones.
func (w *watched) list(k domain.AlertKind) (all, open int) {
	w.t.Helper()
	v, err := w.List(ctx)
	if err != nil {
		w.t.Fatal(err)
	}
	for _, a := range v.Alerts {
		if a.Kind == k {
			all++
			if a.ClosedAt == nil {
				open++
			}
		}
	}
	return all, open
}

func TestAFallIsToldOnce(t *testing.T) {
	w := newWatched(t)
	// Holdings are 32,303,100 of 38,883,100: at 0.8 the account is down 16.62%.
	for i, c := range []struct {
		worth     string
		all, open int
	}{
		{"1", 0, 0}, {"0.9", 0, 0}, {"0.8", 1, 1}, {"0.7", 1, 1}, {"0.7", 1, 1},
		{"0.89", 1, 1},               // down 9.14%: inside the line, not yet clearly over
		{"0.92", 1, 0},               // 6.65%
		{"0.8", 2, 1}, {"1.1", 2, 0}, // a second fall is a second alert
	} {
		w.day(c.worth)
		w.check() // looking again says nothing new
		if all, open := w.list(domain.AlertDrawdown); all != c.all || open != c.open {
			t.Fatalf("step %d at %s: %d alerts, %d open", i, c.worth, all, open)
		}
	}
	v, _ := w.List(ctx)
	if m := v.Alerts[len(v.Alerts)-1].Message; !strings.Contains(m, "16.62%") || !strings.Contains(m, "2026-12-02") {
		t.Errorf("message = %q", m)
	}
	if v.Unread != 2 {
		t.Errorf("unread = %d", v.Unread)
	}
	if v, err := w.Read(ctx, []string{v.Alerts[0].ID, "nope"}); err != nil || v.Unread != 1 || len(v.Alerts) != 2 {
		t.Errorf("after reading one: %+v, %v", v, err)
	}
}

func TestUnknownNeitherOpensNorCloses(t *testing.T) {
	w := newWatched(t)
	w.day("1")
	w.day("0.8")
	w.market.CashFails = map[domain.Currency]bool{domain.USD: true}
	w.day("1") // back up, but the dollars are missing
	if all, open := w.list(domain.AlertDrawdown); all != 1 || open != 1 {
		t.Errorf("closed on partial data: %d, %d", all, open)
	}
	w.market.CashFails, w.market.FxFails = nil, true
	w.day("1")
	if _, open := w.list(domain.AlertDrawdown); open != 1 {
		t.Error("closed on an assumed rate")
	}
	w.market.FxFails = false
	w.day("1")
	if _, open := w.list(domain.AlertDrawdown); open != 0 {
		t.Error("still open")
	}
}

func TestRulesAreWatched(t *testing.T) {
	w := newWatched(t)
	w.day("1")
	if v, _ := w.List(ctx); len(v.Alerts) != 0 {
		t.Fatalf("no rules, yet %+v", v.Alerts)
	}
	if _, err := w.targets.Save(ctx, w.id, 0, targets("sp500", "36", "cash", "64"), false); err != nil {
		t.Fatal(err)
	}
	if err := w.portfolio.SetConcentrationLimit(ctx, "sp500", decimal.NewFromInt(30)); err != nil {
		t.Fatal(err)
	}
	save(t, w.principles, 0, answered(), true) // a cap of 25.71%; risky assets are 83.08%
	w.check()
	w.check()
	if _, open := w.list(domain.AlertRiskCap); open != 1 {
		t.Error("the cap was not told")
	}
	if all, open := w.list(domain.AlertConcentration); all != 1 || open != 1 {
		t.Errorf("concentration: %d, %d", all, open)
	}
	// Cash is short; sp500 at 36.53% is within; what has no target is told only beyond 5 points.
	v, _ := w.List(ctx)
	drift := map[string]string{}
	for _, a := range v.Alerts {
		if a.Kind == domain.AlertDrift {
			drift[a.Subject] = a.Message
		}
	}
	if _, ok := drift["sp500"]; ok || !strings.Contains(drift["cash"], "목표 64%, 지금 16.92%") {
		t.Errorf("drift = %v", drift)
	}
	// A rule taken away ends its alert.
	if err := w.portfolio.RemoveConcentrationLimit(ctx, "sp500"); err != nil {
		t.Fatal(err)
	}
	w.check()
	if _, open := w.list(domain.AlertConcentration); open != 0 {
		t.Error("no limit, yet still open")
	}
}

func TestAFailedRecordIsToldUntilOneIsWhole(t *testing.T) {
	w := newWatched(t)
	w.day("1")
	for range 2 {
		if err := w.Captured(ctx, CaptureRun{State: "failed", Detail: "증권사"}); err != nil {
			t.Fatal(err)
		}
	}
	w.check() // the last whole record is older than the failure
	if all, open := w.list(domain.AlertCapture); all != 1 || open != 1 {
		t.Errorf("%d, %d", all, open)
	}
	w.day("1") // the user asked for one
	if _, open := w.list(domain.AlertCapture); open != 0 {
		t.Error("a whole record did not end it")
	}
}

func TestAddingRiskWaitsDuringAFall(t *testing.T) {
	w := newWatched(t)
	w.day("1")
	save(t, w.principles, 0, answered(), true)
	if _, err := w.targets.Save(ctx, w.id, 0, targets("sp500", "50", "cash", "50"), true); err != nil {
		t.Fatal(err)
	}
	w.day("0.8")
	more, less := targets("sp500", "70", "cash", "30"), targets("sp500", "40", "cash", "60")
	raise := func(v int64) domain.Principles { p := answered(); p.MaxLossKRW = won(v); return p }

	_, err := w.targets.Save(ctx, w.id, 1, more, true)
	if !errors.Is(err, ErrCooling) || !strings.Contains(err.Error(), "2026-12-10") {
		t.Fatalf("more risk at once: %v", err)
	}
	if _, err := w.principles.Save(ctx, 1, raise(8_000_000), true); !errors.Is(err, ErrCooling) {
		t.Fatalf("a higher cap at once: %v", err)
	}
	late := answered()
	late.DrawdownAlertPct = won(40)
	if _, err := w.principles.Save(ctx, 1, late, true); !errors.Is(err, ErrCooling) {
		t.Fatalf("a later warning at once: %v", err)
	}
	// Six days on it still waits, and asking again does not start over.
	w.clock = w.clock.AddDate(0, 0, 6)
	if _, err := w.targets.Save(ctx, w.id, 1, more, true); !errors.Is(err, ErrCooling) || !strings.Contains(err.Error(), "2026-12-10") {
		t.Fatalf("after six days: %v", err)
	}
	w.clock = w.clock.AddDate(0, 0, 1)
	if _, err := w.targets.Save(ctx, w.id, 1, targets("sp500", "90", "cash", "10"), true); !errors.Is(err, ErrCooling) {
		t.Fatalf("more than was asked for: %v", err)
	}
	if _, err := w.targets.Save(ctx, w.id, 1, more, true); err != nil {
		t.Fatalf("after the wait: %v", err)
	}
	if _, err := w.targets.Save(ctx, w.id, 2, less, true); err != nil {
		t.Fatalf("less risk: %v", err)
	}
	if _, err := w.principles.Save(ctx, 1, raise(3_000_000), true); err != nil {
		t.Fatalf("a lower cap: %v", err)
	}
	w.day("1.1")
	if _, err := w.principles.Save(ctx, 2, raise(9_000_000), true); err != nil {
		t.Fatalf("after the fall: %v", err)
	}
}
