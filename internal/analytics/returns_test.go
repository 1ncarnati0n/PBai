package analytics

import (
	"testing"
	"time"

	"github.com/shopspring/decimal"

	"github.com/1ncarnati0n/PBai_backEnd/internal/domain"
)

var day0 = time.Date(2025, 1, 1, 0, 0, 0, 0, time.UTC) // neither 2025 nor 2026 is a leap year

func flows(pairs ...int) (out []Flow) {
	for i := 0; i < len(pairs); i += 2 {
		out = append(out, Flow{Day: day0.AddDate(0, 0, pairs[i]), KRW: decimal.NewFromInt(int64(pairs[i+1])), At: day0.AddDate(0, 0, pairs[i])})
	}
	return out
}

func TestMoneyReturn(t *testing.T) {
	for name, c := range map[string]struct {
		flows          []Flow
		value          string
		days           int
		period, yearly string // "" for none
	}{
		"one year":         {flows(0, 1000), "1100", 365, "10", "10"},
		"two years":        {flows(0, 1000), "1210", 730, "21", "10"},
		"a loss":           {flows(0, 1000), "810", 730, "-19", "-10"},
		"half a year":      {flows(0, 1000), "1100", 182, "10", ""}, // not blown up to a year
		"added later":      {flows(0, 1000, 365, 1000), "2310", 730, "21", "10"},
		"taken out":        {flows(0, 1000, 365, -500), "660", 730, "21", "10"},
		"added today":      {flows(0, 1000, 365, 5000), "6100", 365, "10", "10"}, // new money earned nothing yet
		"nothing changed":  {flows(0, 1000, 100, 500), "1500", 400, "0", "0"},
		"first day":        {flows(0, 1000), "1000", 0, "", ""},
		"no deposit":       {nil, "1000", 365, "", ""},
		"taken before put": {flows(0, -1000, 10, 2000), "1500", 365, "", ""},
		"more out than in": {flows(0, 100, 100, -230, 200, 132), "0", 365, "", ""}, // two rates fit
		"everything gone":  {flows(0, 1000), "0", 365, "", ""},
	} {
		got, ok := ComputeMoneyReturn(c.flows, d(c.value), day0.AddDate(0, 0, c.days))
		if ok != (c.period != "") {
			t.Errorf("%s: ok = %v, %+v", name, ok, got)
			continue
		}
		if !ok {
			continue
		}
		eq(t, name+" period", got.PeriodPct, c.period)
		if (got.YearlyPct == nil) != (c.yearly == "") {
			t.Errorf("%s: yearly = %v", name, got.YearlyPct)
		} else if got.YearlyPct != nil {
			eq(t, name+" yearly", *got.YearlyPct, c.yearly)
		}
	}
}

func TestReplay(t *testing.T) {
	closes := []Close{{"2025-01-01", d("100")}, {"2025-01-03", d("200")}, {"2025-01-06", d("250")}, {"2025-01-07", d("999")}}
	for name, c := range map[string]struct {
		flows []Flow
		want  string
	}{
		"bought and held":     {flows(0, 1000), "2500"},
		"next close":          {flows(0, 1000, 1, 1000), "3750"}, // the 2nd has no trading: 5 units at 200
		"after the last bar":  {flows(0, 1000, 6, 500), "3000"},
		"some taken out":      {flows(0, 1000, 2, -1000), "1250"},
		"more than it became": {flows(0, 1000, 2, -2001), ""},
	} {
		got, ok := Replay(c.flows, closes, "2025-01-06") // the 7th is not looked at
		if ok != (c.want != "") {
			t.Errorf("%s: ok = %v", name, ok)
		} else if ok {
			eq(t, name, got, c.want)
		}
	}
	if _, ok := Replay(flows(0, 1000), closes, "2024-12-31"); ok {
		t.Error("no close yet")
	}
}

func TestSplitRest(t *testing.T) {
	at := func(n int) *time.Time { x := day0.AddDate(0, 0, n); return &x }
	row := func(n int, kind domain.TransactionType, net, tax string) domain.Transaction {
		return domain.Transaction{Type: kind, Currency: domain.KRW, Net: ptr(d(net)), Tax: d(tax), Settled: true, At: at(n)}
	}
	usd := row(5, domain.TxDividend, "10", "1.5")
	usd.Currency, usd.Rate = domain.USD, ptr(d("1400"))
	open := row(5, domain.TxDeposit, "777", "0")
	open.Settled, open.At = false, nil
	rows := []domain.Transaction{
		row(1, domain.TxDeposit, "9999", "0"), // at the start: already in the first snapshot
		row(2, domain.TxDeposit, "1000", "0"), row(3, domain.TxWithdrawal, "300", "0"),
		row(4, domain.TxSell, "500", "7"), usd, open,
		row(6, domain.TxFee, "3", "0"),
		row(9, domain.TxDeposit, "9999", "0"), // after the end
	}
	s, unconverted, unknown := SplitRest(rows, *at(1), *at(8), d("15000"))
	eq(t, "paid in", s.NetPaidInKRW, "700")
	eq(t, "dividends", s.DividendsKRW, "14000") // its tax is already off
	eq(t, "costs", s.CostsKRW, "10")
	eq(t, "rest", s.RestKRW, "310") // 15000 - 700 - 14000 + 10
	if unconverted != 0 || unknown != 0 {
		t.Error(unconverted, unknown)
	}
	usd.Rate = nil
	if _, n, _ := SplitRest([]domain.Transaction{usd}, *at(1), *at(8), d("0")); n != 1 {
		t.Error("a dollar row without a rate must be counted")
	}
}
