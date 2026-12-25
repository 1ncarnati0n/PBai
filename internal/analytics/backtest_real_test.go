package analytics_test

import (
	"math"
	"os"
	"slices"
	"testing"

	"github.com/1ncarnati0n/PBai_backEnd/internal/analytics"
	"github.com/1ncarnati0n/PBai_backEnd/internal/domain"
	"github.com/1ncarnati0n/PBai_backEnd/internal/marketdata/public"
)

// The research (docs/research/tools/method-trend.py on branch
// research/resume-books) worked the trend rule out separately, on the monthly
// file, trading at the very close it decided on and charging a swap 0.1% once.
// With the same two choices the engine must give the same figures.
//
// The research has 7.65% and 7.17% for the rule after tax. It counts what is
// sold at the end of December in the next year and leaves the bills' gains
// untaxed; its script changed in those two ways gives the 7.55% and 7.35% below.
//
// The data are not ours to commit, so this downloads them:
//
//	PBAI_TEST_PUBLIC=1 go test -v -run Research ./internal/analytics
func TestResearchIsReproduced(t *testing.T) {
	if os.Getenv("PBAI_TEST_PUBLIC") == "" {
		t.Skip("downloads real data; set PBAI_TEST_PUBLIC=1")
	}
	sets, err := public.New().History(t.Context())
	if err != nil {
		t.Fatal(err)
	}
	raw := map[domain.HistoryKey][]domain.HistoryPoint{}
	for _, s := range sets {
		raw[s.Key] = s.Points
	}
	m, err := analytics.NewMarket(raw)
	if err != nil {
		t.Fatal(err)
	}
	last := func(month string) int { // the month's last trading day
		return slices.IndexFunc(m.Dates, func(d string) bool { return d[:7] > month }) - 1
	}
	end := len(m.Dates) - 1
	if i := last("2026-10"); i > 0 {
		end = i
	}
	stocks := map[domain.BacktestAsset]float64{domain.USStock: 1}
	for _, c := range []struct {
		before            string
		trend             int
		tax               float64
		cagr, sharpe, mdd float64 // drawdown between month ends
	}{
		{"1927-06", 0, 0, 10.25, 0.45, -83.7}, {"1927-06", 10, 0, 9.60, 0.54, -43.1}, {"1927-06", 10, 0.22, 7.55, 0, 0},
		{"2006-12", 0, 0, 10.94, 0.64, -50.3}, {"2006-12", 0, 0.22, 9.76, 0, 0},
		{"2006-12", 10, 0, 9.18, 0.73, -18.1}, {"2006-12", 10, 0.22, 7.35, 0, 0},
	} {
		start, costs := last(c.before), analytics.Costs{Trade: 0.0005, GainsTax: c.tax}
		r := analytics.Rules{Weights: stocks, Rebalance: "none", TrendMonths: c.trend}
		bills := m.Simulate(analytics.Rules{Weights: map[domain.BacktestAsset]float64{domain.USBill: 1}}, analytics.Costs{}, false, start, end)
		p := m.SimulateLag(r, costs, false, start, end, 0)
		s := m.Describe(p, bills)
		late := m.Describe(m.Simulate(r, costs, false, start, end), bills)
		_, v := m.Monthly(p)
		mdd, peak := 0.0, 0.0
		for _, x := range v {
			peak = max(peak, x)
			mdd = min(mdd, (x/peak-1)*100)
		}
		t.Logf("after %s, trend %2d, tax %.2f: %.2f%% a year, sharpe %.2f, month-end drawdown %.1f%% | a day later %.2f%%, daily drawdown %.1f%%",
			c.before, c.trend, c.tax, s.CAGR, s.Sharpe, mdd, late.CAGR, late.MaxDrawdown)
		if math.Abs(s.CAGR-c.cagr) > 0.03 || (c.tax == 0 && (math.Abs(s.Sharpe-c.sharpe) > 0.011 || math.Abs(mdd-c.mdd) > 0.15)) {
			t.Errorf("the research has %.2f%%, %.2f, %.1f%%", c.cagr, c.sharpe, c.mdd)
		}
	}
}
