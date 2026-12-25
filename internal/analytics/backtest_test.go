package analytics

import (
	"math"
	"math/rand/v2"
	"testing"
	"time"

	"github.com/1ncarnati0n/PBai_backEnd/internal/domain"
)

func near(t *testing.T, what string, got, want, within float64) {
	t.Helper()
	if math.IsNaN(got) || math.Abs(got-want) > within {
		t.Errorf("%s = %.6f, want %.6f", what, got, want)
	}
}

// invented is a market of random weekdays, the same for the same seed.
func invented(from string, days int) map[domain.HistoryKey][]domain.HistoryPoint {
	r := rand.New(rand.NewPCG(1, 2))
	raw := map[domain.HistoryKey][]domain.HistoryPoint{}
	add := func(k domain.HistoryKey, d time.Time, v float64) {
		raw[k] = append(raw[k], domain.HistoryPoint{Date: d.Format(time.DateOnly), Value: v})
	}
	day, _ := time.Parse(time.DateOnly, from)
	yield, fx := 4.0, 1100.0
	for n := 0; n < days; day = day.AddDate(0, 0, 1) {
		if day.Day() == 1 || n == 0 {
			add(domain.HistoryBill, day.AddDate(0, 0, 1-day.Day()), 0.2)
		}
		if day.Weekday() == time.Saturday || day.Weekday() == time.Sunday {
			continue
		}
		n++
		yield, fx = math.Max(0.5, yield+r.NormFloat64()*0.05), fx*(1+r.NormFloat64()*0.005)
		add(domain.HistoryUSExcess, day, r.NormFloat64()*1.2+0.02)
		add(domain.HistoryExUSExcess, day, r.NormFloat64()*1.1+0.02)
		add(domain.HistoryUS10Y, day, yield)
		add(domain.HistoryUSDKRW, day, fx)
	}
	return raw
}

func market(t *testing.T, raw map[domain.HistoryKey][]domain.HistoryPoint) Market {
	t.Helper()
	m, err := NewMarket(raw)
	if err != nil {
		t.Fatal(err)
	}
	return m
}

var (
	mix = map[domain.BacktestAsset]float64{domain.USStock: 0.5, domain.ExUSStock: 0.2, domain.USBond: 0.2, domain.USBill: 0.1}
	all = []Rules{
		{Weights: mix, Rebalance: "none"}, {Weights: mix, Rebalance: "monthly"}, {Weights: mix, Rebalance: "yearly"},
		{Weights: mix, Rebalance: "none", TrendMonths: 5}, {Weights: mix, Rebalance: "yearly", TrendMonths: 3},
		{Weights: map[domain.BacktestAsset]float64{domain.USStock: 1}, Rebalance: "none", TrendMonths: 4},
	}
	taxed = Costs{Trade: 0.001, GainsTax: 0.22, IncomeTax: 0.154, DividendYield: 0.015, Deduction: 0.02}
)

// What a strategy was worth on a day may not depend on anything after it.
// Everything after each day is replaced, and the past must not move.
func TestTheFutureDoesNotLeak(t *testing.T) {
	raw := invented("2001-01-01", 700)
	full := market(t, raw)
	for ri, r := range all {
		start, ok := full.Earliest(r, true)
		if !ok {
			t.Fatal("no start")
		}
		whole := full.Simulate(r, taxed, true, start, len(full.Dates)-1)
		for cut := start + 1; cut < len(full.Dates)-1; cut++ {
			// Around each decision and its trade the next day: anywhere else a leak would not show.
			if !full.monthEnd(cut) && !full.monthEnd(cut-1) && (cut < 2 || !full.monthEnd(cut-2)) {
				continue
			}
			other := map[domain.HistoryKey][]domain.HistoryPoint{}
			for k, points := range raw {
				for _, p := range points {
					if k != domain.HistoryBill && p.Date > full.Dates[cut] { // a month's bill rate is known when it starts
						if k == domain.HistoryUSDKRW || k == domain.HistoryUS10Y {
							p.Value *= 1.5
						} else {
							p.Value = 3 - p.Value
						}
					}
					other[k] = append(other[k], p)
				}
			}
			changed := market(t, other).Simulate(r, taxed, true, start, len(full.Dates)-1)
			for i := 0; i <= cut-start; i++ {
				if math.Abs(whole.Values[i]-changed.Values[i]) > 1e-12 {
					t.Fatalf("rules %d: the value on %s changed with what came after %s", ri, full.Dates[start+i], full.Dates[cut])
				}
			}
		}
	}
}

// A signal seen at a close is traded at the next day's close, so the day
// between still belongs to what was held before.
func TestTradesTheDayAfter(t *testing.T) {
	raw := map[domain.HistoryKey][]domain.HistoryPoint{}
	put := func(date string, v float64) {
		raw[domain.HistoryUSExcess] = append(raw[domain.HistoryUSExcess], domain.HistoryPoint{Date: date, Value: v})
	}
	for _, m := range []string{"2001-01", "2001-02", "2001-03", "2001-04"} {
		raw[domain.HistoryBill] = append(raw[domain.HistoryBill], domain.HistoryPoint{Date: m + "-01"})
	}
	put("2001-01-30", 0)
	put("2001-01-31", 0)
	put("2001-02-01", 10)
	put("2001-02-28", 10) // above its average: stocks
	put("2001-03-01", 0)
	put("2001-03-30", -50) // below: sell, but only tomorrow
	put("2001-04-02", -10) // still held
	put("2001-04-03", -90) // out by now
	m := market(t, raw)
	r := Rules{Weights: map[domain.BacktestAsset]float64{domain.USStock: 1}, Rebalance: "none", TrendMonths: 2}
	start, ok := m.Earliest(r, false)
	if !ok || m.Dates[start] != "2001-03-01" {
		t.Fatalf("start %s", m.Dates[start])
	}
	p := m.Simulate(r, Costs{Trade: 0.01}, false, start, len(m.Dates)-1)
	near(t, "end", p.End, 0.5*0.9*0.98, 1e-12) // sold and bought: twice 1%
	near(t, "turnover", p.Turnover, 1, 1e-12)
}

func TestTaxByHand(t *testing.T) {
	raw := map[domain.HistoryKey][]domain.HistoryPoint{}
	for y := range 3 {
		for mo := range 12 {
			d := time.Date(2001+y, time.Month(mo+1), 1, 0, 0, 0, 0, time.UTC)
			raw[domain.HistoryBill] = append(raw[domain.HistoryBill], domain.HistoryPoint{Date: d.Format(time.DateOnly)})
			raw[domain.HistoryUSExcess] = append(raw[domain.HistoryUSExcess], domain.HistoryPoint{Date: d.Format(time.DateOnly)})
		}
	}
	raw[domain.HistoryUSExcess][6].Value = 100 // doubles in July 2001
	m := market(t, raw)
	stock := Rules{Weights: map[domain.BacktestAsset]float64{domain.USStock: 1}, Rebalance: "none"}
	p := m.Simulate(stock, Costs{GainsTax: 0.22, Deduction: 0.1}, false, 0, len(m.Dates)-1)
	near(t, "held to the end, taxed once", p.End, 2-0.22*0.9, 1e-12)
	near(t, "nothing paid before", p.Values[len(p.Values)-1], 2, 1e-12)

	// Half in bills, restored each year: a quarter of the gain is realised on
	// the first trading day after December, inside the second year.
	half := Rules{Weights: map[domain.BacktestAsset]float64{domain.USStock: 0.5, domain.USBill: 0.5}, Rebalance: "yearly"}
	p = m.Simulate(half, Costs{GainsTax: 0.22}, false, 0, len(m.Dates)-1)
	// 1.0 stock on a basis of 0.5 and 0.5 bills; 0.25 is sold, gaining 0.125.
	near(t, "after the first tax", p.Values[24], 1.5-0.22*0.125, 1e-12)
	// The tax was paid out of both in proportion, so 0.375 of gain is left on what remains.
	left := 1.5 - 0.22*0.125
	near(t, "after the last", p.End, left-0.22*0.375*left/1.5, 1e-12)

	dividends := m.Simulate(stock, Costs{IncomeTax: 0.5, DividendYield: 0.252}, false, 0, 1)
	near(t, "half of a day's dividend", dividends.End, 1-0.0005, 1e-12)
}

func TestTenYearBond(t *testing.T) {
	// From 4% to 5% in a year: a 4% coupon and a nine-year 4% bond priced at 5%.
	_, level, coupon := tenYear([]domain.HistoryPoint{{Date: "2001-01-01", Value: 4}, {Date: "2002-01-01", Value: 5}})
	want, c := 0.0, 0.04
	for i := 1; i <= 18; i++ {
		want += c / 2 / math.Pow(1.025, float64(i))
	}
	want += 1/math.Pow(1.025, 18) + c
	near(t, "return", level[1], want, 1e-3)
	near(t, "coupon", coupon[1], 0.04, 1e-4)
}

func TestWonFollowsTheDollar(t *testing.T) {
	m := market(t, invented("2001-01-01", 300))
	r := Rules{Weights: mix, Rebalance: "none"}
	end := len(m.Dates) - 1
	usd, krw := m.Simulate(r, Costs{}, false, 0, end), m.Simulate(r, Costs{}, true, 0, end)
	near(t, "won", krw.End, usd.End*m.FX[end]/m.FX[0], 1e-9)
}

func TestGapsAreRefused(t *testing.T) {
	raw := invented("2001-01-01", 300)
	raw[domain.HistoryUSDKRW] = append(raw[domain.HistoryUSDKRW][:100], raw[domain.HistoryUSDKRW][130:]...)
	if _, err := NewMarket(raw); err == nil {
		t.Error("a month without an exchange rate was filled in")
	}
}

func TestDescribe(t *testing.T) {
	m := market(t, invented("2000-12-29", 1100))
	path := Path{Start: 0}
	for i := range m.Dates { // up 1% a month end, but for a fall in 2002
		v := 1.0
		if i > 0 {
			v = path.Values[i-1]
			if m.monthEnd(i-1) || i == 1 {
				v *= 1.01
			}
			if m.Dates[i] == "2002-06-12" {
				v *= 0.7
			}
		}
		path.Values = append(path.Values, v)
	}
	path.End = path.Values[len(path.Values)-1]
	s := m.Describe(path, m.Simulate(Rules{Weights: map[domain.BacktestAsset]float64{domain.USBill: 1}}, Costs{}, false, 0, len(m.Dates)-1))
	near(t, "drawdown", s.MaxDrawdown, -30, 1e-9)
	if s.TroughDate != "2002-06-12" || s.WorstYearName != "2002" {
		t.Errorf("%+v", s)
	}
	near(t, "worst year", s.WorstYear, (math.Pow(1.01, 12)*0.7-1)*100, 1e-9)
}

func TestMoreTriesLessConfidence(t *testing.T) {
	e := Edge{Months: 241, Ratio: 0.15, Kurt: 3}
	one, ten, hundred := e.Confidence(1), e.Confidence(10), e.Confidence(100)
	near(t, "one try", one, 0.9898, 0.001) // z = 0.15·√240/√(1+0.5·0.0225) = 2.311
	if !(one > ten && ten > hundred) {
		t.Errorf("%v %v %v", one, ten, hundred)
	}
	near(t, "no edge", Edge{Months: 241, Kurt: 3}.Confidence(1), 0.5, 1e-12)
	near(t, "quantile", quantile(0.975), 1.959964, 1e-5)
}
