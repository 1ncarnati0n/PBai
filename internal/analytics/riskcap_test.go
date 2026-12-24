package analytics

import (
	"testing"

	"github.com/shopspring/decimal"

	"github.com/1ncarnati0n/PBai_backEnd/internal/domain"
)

func TestComputeRiskCap(t *testing.T) {
	won := func(s string) *decimal.Decimal { v := d(s); return &v }
	for name, c := range map[string]struct {
		monthly, goals, loss, crash, assets, risky string // loss "" = not answered
		cap, capacity, tolerance                   string
		over                                       bool
	}{
		// The agreed example: 50M won, 20M set aside, 10M bearable, 50% crash.
		"tolerance decides":  {"5000000", "5000000", "10000000", "50", "50000000", "20000001", "40", "60", "40", true},
		"exactly at the cap": {"5000000", "5000000", "10000000", "50", "50000000", "20000000", "40", "60", "40", false},
		"floor decides":      {"5000000", "25000000", "10000000", "50", "50000000", "0", "20", "20", "40", false},
		"floor above assets": {"5000000", "90000000", "10000000", "50", "50000000", "1", "0", "0", "40", true},
		"never above 100":    {"0", "0", "90000000", "50", "50000000", "50000000", "100", "100", "100", false},
		"no loss answer":     {"5000000", "5000000", "", "50", "50000000", "0", "60", "60", "", false},
		"no loss at all":     {"0", "0", "0", "50", "50000000", "1", "0", "100", "0", true},
		"rounds down":        {"0", "10000000", "", "50", "30000000", "0", "66.66", "66.66", "", false},
	} {
		p := domain.DefaultPrinciples()
		p.MonthlyEssentialKRW, p.NearTermGoalsKRW, p.CrashPct = won(c.monthly), won(c.goals), d(c.crash)
		if c.loss != "" {
			p.MaxLossKRW = won(c.loss)
		}
		got := ComputeRiskCap(p, d(c.assets), d(c.risky))
		eq(t, name+" cap", got.CapPct, c.cap)
		eq(t, name+" capacity", got.CapacityPct, c.capacity)
		if (got.TolerancePct == nil) != (c.tolerance == "") {
			t.Errorf("%s: tolerance = %v", name, got.TolerancePct)
		} else if got.TolerancePct != nil {
			eq(t, name+" tolerance", *got.TolerancePct, c.tolerance)
		}
		if got.Over != c.over {
			t.Errorf("%s: over = %v", name, got.Over)
		}
		if p.MaxLossKRW != nil && got.CrashLossKRW.GreaterThan(*p.MaxLossKRW) {
			t.Errorf("%s: crash loss %s is above the answer %s", name, got.CrashLossKRW, *p.MaxLossKRW)
		}
	}
}
