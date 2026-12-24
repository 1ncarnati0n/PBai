package app

import (
	"errors"
	"testing"
	"time"

	"github.com/shopspring/decimal"

	"github.com/1ncarnati0n/PBai_backEnd/internal/domain"
)

func daily(closes map[string]int64, dates ...string) []domain.Bar {
	var out []domain.Bar
	for _, d := range dates {
		if p, ok := closes[d]; ok {
			v := decimal.NewFromInt(p)
			out = append(out, domain.Bar{Date: d, Open: v, High: v, Low: v, Close: v, Volume: v})
		}
	}
	return out
}

func TestCompareUsesDaysAllTraded(t *testing.T) {
	r := &scripted{}
	c := NewCharts(r, newStore(t), "mock")
	// 10:00 on the 9th in Seoul: that day's Korean bar is not over yet.
	c.now = func() time.Time { return time.Date(2026, 1, 9, 1, 0, 0, 0, time.UTC) }
	days := []string{"2026-01-02", "2026-01-05", "2026-01-06", "2026-01-07", "2026-01-08", "2026-01-09"}
	r.bars = daily(map[string]int64{"2026-01-02": 50, "2026-01-05": 100, "2026-01-07": 110, "2026-01-08": 120, "2026-01-09": 999}, days...)
	mustChart(t)(c.Capture(ctx, domain.MarketKR, "A", ChartOptions{}))

	v, err := c.Compare(ctx, []string{"KR:A", "US:B"}, "", "")
	if err != nil || len(v.Missing) != 1 || v.Missing[0].Code != "B" || len(v.Items) != 0 {
		t.Fatalf("missing: %+v, %v", v, err)
	}
	r.bars = daily(map[string]int64{"2026-01-05": 200, "2026-01-06": 150, "2026-01-07": 180}, days...)
	mustChart(t)(c.Capture(ctx, domain.MarketUS, "B", ChartOptions{}))

	v, err = c.Compare(ctx, []string{"KR:a", "US:B"}, "", "")
	if err != nil {
		t.Fatal(err)
	}
	// From the 5th, where both begin, to the 7th, where the second one ends.
	if v.From != "2026-01-05" || v.To != "2026-01-07" || len(v.Dates) != 3 {
		t.Fatalf("%s ~ %s, %v", v.From, v.To, v.Dates)
	}
	a, b := v.Items[0], v.Items[1]
	if a.ReturnPct.String() != "10" || b.ReturnPct.String() != "-10" || b.MaxDrawdownPct.String() != "-25" {
		t.Errorf("returns %s %s, fall %s", a.ReturnPct, b.ReturnPct, b.MaxDrawdownPct)
	}
	if a.Values[1] != nil || !a.Values[0].IsZero() || b.Values[1].String() != "-25" {
		t.Errorf("values %v %v", a.Values, b.Values)
	}
	if a.LastDate != "2026-01-08" { // the 9th is unfinished
		t.Errorf("last date %s", a.LastDate)
	}

	one, err := c.Compare(ctx, []string{"KR:A"}, "2026-01-06", "2026-01-31")
	if err != nil || one.From != "2026-01-07" || one.To != "2026-01-08" || one.Items[0].StartClose.String() != "110" {
		t.Errorf("one: %+v, %v", one, err)
	}
	for name, in := range map[string][]string{"twice": {"KR:A", "KR:a"}, "none": {}, "market": {"JP:A"}, "six": {"KR:1", "KR:2", "KR:3", "KR:4", "KR:5", "KR:6"}} {
		if _, err := c.Compare(ctx, in, "", ""); !errors.Is(err, ErrInvalid) {
			t.Errorf("%s: %v", name, err)
		}
	}
	if _, err := c.Compare(ctx, []string{"KR:A"}, "2026-01-08", ""); !errors.Is(err, ErrInvalid) {
		t.Errorf("one day: %v", err)
	}
}
