package analytics

import (
	"math"
	"testing"
	"time"
)

func valued(krw ...string) (out []Valued) {
	for i, v := range krw {
		at := day0.AddDate(0, 0, i)
		out = append(out, Valued{At: at, Date: at.Format(time.DateOnly), KRW: d(v)})
	}
	return out
}

func flowAt(hours int, krw string) Flow {
	at := day0.Add(time.Duration(hours) * time.Hour)
	return Flow{Day: at.Truncate(24 * time.Hour), KRW: d(krw), At: at}
}

func TestRiskLeavesDepositsOut(t *testing.T) {
	for name, c := range map[string]struct {
		points            []Valued
		flows             []Flow
		now, max, peakDay string
	}{
		"a plain fall":     {valued("1000", "1200", "900"), nil, "-25", "-25", "2025-01-02"},
		"half recovered":   {valued("1000", "800", "900"), nil, "-10", "-20", "2025-01-01"},
		"at the top":       {valued("1000", "800", "1100"), nil, "0", "-20", "2025-01-03"},
		"money taken out":  {valued("1000", "500"), []Flow{flowAt(12, "-500")}, "0", "0", "2025-01-02"},
		"a hidden fall":    {valued("1000", "1400"), []Flow{flowAt(12, "500")}, "-10", "-10", "2025-01-01"}, // 900 without the deposit
		"before the start": {valued("1000", "900"), []Flow{flowAt(0, "5000")}, "-10", "-10", "2025-01-01"},
		"after the end":    {valued("1000", "900"), []Flow{flowAt(25, "5000")}, "-10", "-10", "2025-01-01"},
		"over two days":    {valued("1000", "1900", "1710"), []Flow{flowAt(24, "1000")}, "-19", "-19", "2025-01-01"}, // 0.9 x 0.9
	} {
		r, ok := ComputeRisk(c.points, c.flows)
		if !ok {
			t.Errorf("%s: withheld", name)
			continue
		}
		eq(t, name+" now", r.DrawdownPct, c.now)
		eq(t, name+" max", r.MaxDrawdownPct, c.max)
		if r.PeakDate != c.peakDay || r.VolatilityPct != nil {
			t.Errorf("%s: peak %s, volatility %v", name, r.PeakDate, r.VolatilityPct)
		}
	}
	for name, points := range map[string][]Valued{"one day": valued("1000"), "empty account": valued("0", "1000")} {
		if _, ok := ComputeRisk(points, nil); ok {
			t.Errorf("%s: computed", name)
		}
	}
	if _, ok := ComputeRisk(valued("1000", "900"), []Flow{flowAt(12, "900")}); ok {
		t.Error("a deposit larger than what is there cannot be right")
	}
}

func TestVolatilityIsPerYearOfRealTime(t *testing.T) {
	// 1% up and back every day: ln(1.01) a day over 365 days a year.
	var krw []string
	for i := range 41 {
		krw = append(krw, []string{"10000", "10100"}[i%2])
	}
	want := math.Log(1.01) * math.Sqrt(365) * 100 // 19.01
	r, ok := ComputeRisk(valued(krw...), nil)
	if !ok || r.VolatilityPct == nil || math.Abs(r.VolatilityPct.InexactFloat64()-want) > 0.01 {
		t.Errorf("volatility = %v, want %.2f", r.VolatilityPct, want)
	}
	// The same moves over twice the time are smaller per year.
	slow := valued(krw...)
	for i := range slow {
		slow[i].At = day0.AddDate(0, 0, 2*i)
	}
	if r, _ = ComputeRisk(slow, nil); r.VolatilityPct == nil || math.Abs(r.VolatilityPct.InexactFloat64()-want/math.Sqrt2) > 0.01 {
		t.Errorf("slow volatility = %v", r.VolatilityPct)
	}
	if r, _ = ComputeRisk(valued(krw[:20]...), nil); r.VolatilityPct != nil {
		t.Error("19 moves are too few")
	}
}
