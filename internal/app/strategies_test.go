package app

import (
	"context"
	"errors"
	"slices"
	"strings"
	"testing"
	"time"

	"github.com/shopspring/decimal"

	"github.com/1ncarnati0n/PBai_backEnd/internal/domain"
	"github.com/1ncarnati0n/PBai_backEnd/internal/marketdata/mock"
	"github.com/1ncarnati0n/PBai_backEnd/internal/storage/sqlite"
)

// pricing invents prices up to the virtual clock and can lose or change some.
type pricing struct {
	*mock.Provider
	reads int
	lose  string // code and date without a bar
	scale map[string]string
	shift string // code and date whose close is told 1% higher
}

func (q *pricing) read(s domain.BarSet, code string) domain.BarSet {
	q.reads++
	s.Bars = slices.DeleteFunc(slices.Clone(s.Bars), func(b domain.Bar) bool { return code+b.Date == q.lose })
	for i := range s.Bars {
		if f := q.scale[code]; f != "" {
			s.Bars[i].Close = s.Bars[i].Close.Mul(decimal.RequireFromString(f))
		}
		if code+s.Bars[i].Date == q.shift {
			s.Bars[i].Close = s.Bars[i].Close.Mul(decimal.RequireFromString("1.01"))
		}
	}
	return s
}

func (q *pricing) DailyBars(ctx context.Context, m domain.Market, code string) (domain.BarSet, error) {
	s, err := q.Provider.DailyBars(ctx, m, code)
	return q.read(s, code), err
}

func (q *pricing) RecentBars(ctx context.Context, m domain.Market, code string) (domain.BarSet, error) {
	s, err := q.Provider.RecentBars(ctx, m, code)
	return q.read(s, code), err
}

type trial struct {
	*Strategies
	t     *testing.T
	w     *watched
	quote *pricing
}

func newTrial(t *testing.T) *trial {
	t.Helper()
	w := newWatched(t)
	must(t)(w.portfolio.Capture(ctx, w.id))
	store := w.portfolio.store.(*sqlite.Store)
	b := NewBacktests(store, mock.New())
	if _, err := b.Refresh(ctx); err != nil {
		t.Fatal(err)
	}
	m := mock.New()
	m.Now = func() time.Time { return w.clock }
	x := &trial{t: t, w: w, quote: &pricing{Provider: m, scale: map[string]string{}}}
	x.Strategies = NewStrategies(store, b, w.principles, w.Alerts, x.quote)
	x.now, b.now = m.Now, m.Now
	return x
}

func (x *trial) card(name string, trend int) domain.StrategyCard {
	spec := defaults(x.t, x.backtests)
	spec.TrendMonths = trend
	return domain.StrategyCard{Name: name, Hypothesis: "크게 내리기 전에 나온다", Reason: "goal", Spec: spec, MaxDrawdownPct: decimal.NewFromInt(100), MaxLagPct: decimal.NewFromInt(20)}
}

func (x *trial) register(c domain.StrategyCard) StrategyView {
	x.t.Helper()
	v, err := x.Register(ctx, c)
	if err != nil || v.Notice != "" {
		x.t.Fatal(err, v.Notice)
	}
	return v.Items[0]
}

func (x *trial) automation(a domain.StrategyAutomation, satellite string) {
	x.t.Helper()
	v := got(x.principles.Get(ctx))
	p := v.Principles
	p.StrategyAutomation, p.SatelliteMaxPct = a, decimal.RequireFromString(satellite)
	if _, err := x.principles.Save(ctx, v.Version, p, true); err != nil {
		x.t.Fatal(err)
	}
}

// pass lets days go by with the server on, looking once each evening in New York.
func (x *trial) pass(days int) {
	x.t.Helper()
	for range days {
		x.w.clock = x.w.clock.AddDate(0, 0, 1)
		if err := x.Advance(ctx); err != nil {
			x.t.Fatal(err)
		}
	}
}

func (x *trial) see(id string) StrategyView {
	x.t.Helper()
	for _, s := range got(x.List(ctx)).Items {
		if s.ID == id {
			return s
		}
	}
	x.t.Fatal("no such strategy")
	return StrategyView{}
}

func (x *trial) check(id, which string) PaperCheck {
	x.t.Helper()
	for _, c := range x.see(id).Paper.Checks {
		if c.ID == which {
			return c
		}
	}
	x.t.Fatal("no check " + which)
	return PaperCheck{}
}

func (x *trial) open() (subjects []string) {
	for _, a := range got(x.w.List(ctx)).Alerts {
		if a.Kind == domain.AlertStrategy && a.ClosedAt == nil {
			subjects = append(subjects, a.Subject)
		}
	}
	return subjects
}

func wants(t *testing.T, err, kind error, text string) {
	t.Helper()
	if !errors.Is(err, kind) || !strings.Contains(err.Error(), text) {
		t.Errorf("got %v, want %v with %q", err, kind, text)
	}
}

// From a written card to use and back, as the roadmap asks.
func TestAStrategyFromCardToUseAndBack(t *testing.T) {
	t.Parallel()
	x := newTrial(t)
	x.automation(domain.AutoPaper, "0")
	a := x.register(x.card("추세", 10))
	if a.State != "paper" || a.TriedBefore || a.Tries != 0 || !a.Test.Passed || a.Test.LeftAlone == nil || a.Paper.Ready || len(a.Instruments) != 3 {
		t.Fatalf("%+v %+v", a, a.Test)
	}
	give := ApproveInput{SharePct: decimal.NewFromInt(10), Note: "써 보자"}
	_, err := x.Approve(ctx, a.ID, give)
	wants(t, err, ErrInvalid, "점검")

	x.pass(100) // from 1 December to 11 March; it starts on a month end
	a = x.see(a.ID)
	if !a.Paper.Ready || len(a.Paper.Decisions) != 4 || a.Paper.Decisions[0].Date != "2027-02-26" || !a.Paper.Mock {
		t.Fatalf("%+v", a.Paper)
	}
	if !slices.Contains(x.open(), "ready:"+a.ID) {
		t.Errorf("not told it can be decided: %v", x.open())
	}

	_, err = x.Approve(ctx, a.ID, give)
	wants(t, err, ErrInvalid, "최대 비중")
	x.automation(domain.AutoPaper, "20")
	_, err = x.Approve(ctx, a.ID, give)
	wants(t, err, ErrNeedsConfirmation, "주문은 하지 않습니다")
	give.Confirmed = true
	stale := give
	stale.Current = "another"
	_, err = x.Approve(ctx, a.ID, stale)
	wants(t, err, ErrConflict, "")
	v, err := x.Approve(ctx, a.ID, give)
	if err != nil || v.Current != a.ID || v.Previous != "" || v.NextDecision == nil {
		t.Fatal(v.Current, v.Previous, err)
	}
	use, sum := v.Items[0].Use, decimal.Zero
	for _, l := range use.Lines {
		sum = sum.Add(l.Pct)
	}
	if !sum.Equal(give.SharePct) || use.AmountKRW == nil || !use.AmountKRW.IsPositive() || use.Over {
		t.Errorf("%+v", use)
	}
	if slices.Contains(x.open(), "ready:"+a.ID) {
		t.Error("still asks for a decision")
	}

	// A second one has to wait for the next date, unless it mends a defect.
	b := x.register(x.card("다른 추세", 6))
	fix := x.card("고친 추세", 8)
	fix.Reason = "defect"
	c := x.register(fix)
	x.pass(110)
	give.Current = a.ID
	_, err = x.Approve(ctx, b.ID, give)
	wants(t, err, ErrInvalid, "12개월마다")
	if v, err = x.Approve(ctx, c.ID, give); err != nil || v.Current != c.ID || v.Previous != a.ID {
		t.Fatal(v.Current, v.Previous, err)
	}

	// The one to go back to was kept up, so it can be used at once.
	x.pass(40)
	if v, err = x.Revert(ctx, c.ID, "계산이 틀렸다"); err != nil || v.Current != a.ID || v.Previous != "" {
		t.Fatal(v.Current, v.Previous, err)
	}
	if back, gone := x.see(a.ID), x.see(c.ID); back.State != "active" || back.Paper.To != x.see(b.ID).Paper.To || gone.State != "former" || gone.Log[len(gone.Log)-1].Note != "계산이 틀렸다" {
		t.Errorf("%s to %s, %s", back.State, back.Paper.To, gone.State)
	}
	_, err = x.Revert(ctx, c.ID, "두 번 누름")
	wants(t, err, ErrConflict, "")
	if v, err = x.Revert(ctx, a.ID, "그만"); err != nil || v.Current != "" {
		t.Fatal(v.Current, err)
	}
}

func TestTheCardDecidesWhatFails(t *testing.T) {
	t.Parallel()
	x := newTrial(t)
	c := x.card("깊음", 10)
	c.MaxDrawdownPct = decimal.RequireFromString("0.5")
	f := x.register(c)
	if f.State != "failed" || len(f.Test.Failures) != 1 || f.Paper != nil {
		t.Fatalf("%s %+v", f.State, f.Test)
	}
	_, err := x.StartPaper(ctx, f.ID)
	wants(t, err, ErrConflict, "")

	// The same rules again: it is written down that they had been seen.
	if again := x.register(x.card("다시", 10)); !again.TriedBefore || again.Tries != 1 {
		t.Errorf("%v after %d tries", again.TriedBefore, again.Tries)
	}
	c.Hypothesis = " "
	_, err = x.Register(ctx, c)
	wants(t, err, ErrInvalid, "왜")
}

func TestThePrinciplesSayHowFarItGoesAlone(t *testing.T) {
	t.Parallel()
	x := newTrial(t)
	for auto, state := range map[domain.StrategyAutomation]string{domain.AutoPropose: "registered", domain.AutoBacktest: "tested", domain.AutoPaper: "paper"} {
		x.automation(auto, "0")
		s := x.register(x.card(string(auto), 10))
		if s.State != state {
			t.Errorf("%s: %s", auto, s.State)
		}
		if auto == domain.AutoPropose {
			if _, err := x.Test(ctx, s.ID); err != nil {
				t.Error(err)
			}
			if _, err := x.StartPaper(ctx, s.ID); err != nil {
				t.Error(err)
			}
		}
	}
	x.automation(domain.AutoPaper, "0")
	v, err := x.Register(ctx, x.card("셋째", 10))
	if err != nil || v.Items[0].State != "tested" || !strings.Contains(v.Notice, "2개까지") {
		t.Fatal(v.Items[0].State, v.Notice, err)
	}
	for _, s := range v.Items {
		if s.State == "paper" {
			if _, err := x.Drop(ctx, s.ID, "자리를 비운다"); err != nil {
				t.Fatal(err)
			}
			break
		}
	}
	if v, err = x.StartPaper(ctx, v.Items[0].ID); err != nil || v.Items[0].State != "paper" {
		t.Error(err)
	}
}

func TestPaperRunFindsFaults(t *testing.T) {
	t.Parallel()
	x := newTrial(t)
	x.automation(domain.AutoPaper, "0")
	id := x.register(x.card("추세", 10)).ID
	x.pass(3)
	reads := x.quote.reads
	for range 10 {
		if err := x.Advance(ctx); err != nil {
			t.Fatal(err)
		}
	}
	if x.quote.reads != reads {
		t.Errorf("downloaded %d times for no new day", x.quote.reads-reads)
	}

	// A price that does not come stops the record; once it comes, nothing is left out.
	x.quote.lose = "IEF2026-12-08"
	x.pass(6) // to 10 December
	if s := x.see(id); s.Paper.To != "2026-12-07" || x.check(id, "data").State != "bad" || !slices.Contains(x.open(), "wrong:"+id) {
		t.Errorf("to %s, %+v, %v", s.Paper.To, x.check(id, "data"), x.open())
	}
	x.quote.lose = ""
	x.pass(1)
	if s := x.see(id); !slices.Contains(s.Paper.Dates, "2026-12-08") || x.check(id, "data").State != "ok" || slices.Contains(x.open(), "wrong:"+id) {
		t.Errorf("%v %+v", s.Paper.Dates, x.check(id, "data"))
	}

	// A split changes every price but no return.
	x.quote.scale["VTI"] = "0.5"
	x.pass(3)
	if c := x.check(id, "revised"); c.State != "ok" {
		t.Errorf("a split is taken for a revision: %+v", c)
	}
	x.quote.shift = "VTI2026-12-09"
	before := x.see(id).Paper.Values
	x.pass(3)
	if c := x.check(id, "revised"); c.State != "note" || !slices.EqualFunc(before, x.see(id).Paper.Values[:len(before)], decimal.Decimal.Equal) {
		t.Errorf("%+v", c)
	}

	// Off for two months: every day is made up, and the month ends say they are late.
	x.w.clock = x.w.clock.AddDate(0, 5, 0)
	if x.check(id, "data").State != "bad" {
		t.Error("silent about a record that stopped")
	}
	x.pass(1)
	s := x.see(id)
	late := 0
	for _, d := range s.Paper.Decisions {
		if d.Late {
			late++
		}
	}
	if late < 4 || s.Paper.Ready || x.check(id, "decisions").State != "wait" || x.check(id, "replay").State != "ok" {
		t.Errorf("%d late, %+v", late, s.Paper.Checks)
	}

	// Were a recorded value to come out differently, it would be noticed.
	all := got(x.read(ctx))
	c := all.find(id)
	r := got(x.recorded(ctx, c))
	p := got(r.paper(c))
	r.days[4].Value *= 1.0001
	c.decisions[1].Weights = []BacktestWeight{{Asset: domain.USBill, Pct: decimal.NewFromInt(99)}}
	if d := replay(p, r, c, false); len(d) != 2 || d[0] != r.days[4].Date {
		t.Errorf("found %v", d)
	}
}

func TestMonthEndIsKnownInTime(t *testing.T) {
	at := func(s string) time.Time { return got(time.ParseInLocation("2006-01-02 15", s, newYork)) }
	for _, x := range []struct {
		last, now string
		want      bool
	}{
		{"2027-02-26", "2027-02-26 21", true},  // a Friday, and March starts on Monday
		{"2027-02-25", "2027-02-25 21", false}, // one more to come
		{"2024-03-28", "2024-03-29 21", false}, // Good Friday: not known yet
		{"2024-03-28", "2024-04-01 01", true},  // but before April's first session
	} {
		if monthClosed(x.last, at(x.now)) != x.want {
			t.Errorf("%s at %s", x.last, x.now)
		}
	}
	if d := lastClose(at("2027-03-01 19")); d != "2027-02-26" {
		t.Errorf("Monday before its close: %s", d)
	}
}
