package analytics

import (
	"fmt"
	"testing"

	"github.com/shopspring/decimal"
)

func closesOf(prices ...int64) []Close {
	out := make([]Close, len(prices))
	for i, p := range prices {
		out[i] = Close{Date: fmt.Sprintf("d%d", i), Price: decimal.NewFromInt(p)}
	}
	return out
}

func TestPerformance(t *testing.T) {
	// 120 to 90 is the deepest fall, not the later one from the higher 135.
	p := PerformanceOf(closesOf(100, 120, 90, 135, 108))
	if p.ReturnPct.String() != "8" || p.MaxDrawdownPct.String() != "-25" || p.PeakDate != "d1" || p.TroughDate != "d2" || p.Days != 4 || p.VolatilityPct != nil {
		t.Errorf("%+v", p)
	}
	if p := PerformanceOf(closesOf(100, 110)); !p.MaxDrawdownPct.IsZero() || p.PeakDate != "" {
		t.Errorf("never fell: %+v", p)
	}
}

func TestPerformanceVolatility(t *testing.T) {
	// 20 returns of +-ln 1.1: mean 0, so sqrt(20/19 * 252) * ln 1.1 = 155.2308%.
	prices := []int64{100}
	for i := range 20 {
		prices = append(prices, []int64{110, 100}[i%2])
	}
	p := PerformanceOf(closesOf(prices...))
	if p.VolatilityPct == nil || p.VolatilityPct.String() != "155.2308" {
		t.Errorf("volatility = %v", p.VolatilityPct)
	}
	if p := PerformanceOf(closesOf(prices[:20]...)); p.VolatilityPct != nil {
		t.Errorf("19 returns gave %v", p.VolatilityPct)
	}
}
