package analytics

import (
	"testing"

	"github.com/shopspring/decimal"

	"github.com/1ncarnati0n/PBai_backEnd/internal/classify"
	"github.com/1ncarnati0n/PBai_backEnd/internal/domain"
)

// An account of 1,000: index 500, a leveraged fund 100, gold not targeted 100, cash 300.
func driftSample() []DriftLine {
	u := Underlyings{
		Groups: []UnderlyingGroup{
			{ID: "sp500", Label: "S&P 500", ValueKRW: d("500"), GrossPct: ptr(d("50"))},
			{ID: "US:NVDA", Label: "NVIDIA", ValueKRW: d("100"), GrossPct: ptr(d("20"))},
			{ID: "gold", Label: "금", ValueKRW: d("100")},
		},
		Choices: []classify.Asset{{ID: "silver", Label: "은"}},
	}
	t := domain.Targets{BandPct: d("5"), Lines: []domain.TargetLine{
		{ID: "sp500", Pct: d("60")}, {ID: "US:NVDA", Pct: d("15")}, {ID: "silver", Pct: d("5")}, {ID: domain.TargetCash, Pct: d("20")},
	}}
	return ComputeDrift(t, u, d("300"), d("1000"))
}

func TestComputeDrift(t *testing.T) {
	want := []struct {
		id, label, drift string
		state            DriftState
		targeted         bool
	}{
		{"sp500", "S&P 500", "-10", DriftUnder, true},
		{"US:NVDA", "NVIDIA", "-5", DriftWithin, true}, // exactly at the band; by value, not by leverage
		{"silver", "은", "-5", DriftWithin, true},       // targeted, not held
		{"cash", "", "10", DriftOver, true},
		{"gold", "금", "10", DriftOver, false}, // held, not targeted
	}
	got := driftSample()
	if len(got) != len(want) {
		t.Fatalf("%d lines", len(got))
	}
	for i, w := range want {
		g := got[i]
		if g.ID != w.id || g.Label != w.label || !g.DriftPct.Equal(d(w.drift)) || g.State != w.state || g.Targeted != w.targeted {
			t.Errorf("line %d = %+v, want %+v", i, g, w)
		}
	}
	if got[4].GrossPct != nil {
		t.Error("an unknown factor must stay unknown")
	}
}

func TestSplitContribution(t *testing.T) {
	room := func(s string) *decimal.Decimal { return ptr(d(s)) }
	for name, c := range map[string]struct {
		amount              string
		room                *decimal.Decimal
		sp500, nvda, silver string
		cash, held          string
	}{
		// Shortfalls are 100, 50 and 50; cash is at its target once 100 leaves it.
		"cash, all short": {"100", nil, "50", "25", "25", "0", "0"},
		"capped":          {"100", room("50"), "25", "12", "12", "51", "50"},
		"no room":         {"100", room("-10"), "0", "0", "0", "100", "100"},
		"enough room":     {"100", room("100"), "50", "25", "25", "0", "0"},
	} {
		got := SplitContribution(driftSample(), d("1000"), d(c.amount), true, c.room)
		by := map[string]decimal.Decimal{}
		for _, b := range got.Buys {
			by[b.ID] = b.AmountKRW
		}
		for id, w := range map[string]string{"sp500": c.sp500, "US:NVDA": c.nvda, "silver": c.silver} {
			eq(t, name+" "+id, by[id], w)
		}
		eq(t, name+" cash", got.CashKRW, c.cash)
		eq(t, name+" held back", got.HeldBackKRW, c.held)
	}

	// New money: every won is accounted for, and nothing is bought past its target.
	for _, amount := range []string{"1", "7", "180", "999", "1000000"} {
		got := SplitContribution(driftSample(), d("1000"), d(amount), false, nil)
		sum := got.CashKRW
		for _, b := range got.Buys {
			sum = sum.Add(b.AmountKRW)
			if b.ID == "gold" || b.AfterPct.GreaterThan(b.TargetPct) {
				t.Errorf("%s: bought %+v", amount, b)
			}
		}
		eq(t, amount+" in total", sum, amount)
		if got.CashKRW.IsNegative() {
			t.Errorf("%s: cash %s", amount, got.CashKRW)
		}
	}
}
