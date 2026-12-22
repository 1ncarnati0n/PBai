package analytics

import (
	"testing"

	"github.com/shopspring/decimal"

	"github.com/1ncarnati0n/PBai_backEnd/internal/domain"
)

func TestMarketExposure(t *testing.T) {
	dec := decimal.RequireFromString
	h := func(m domain.Market, c domain.Currency, code, value, factor string) domain.Holding {
		x := domain.Holding{Market: m, Currency: c, Code: code, Name: code, Evaluation: dec(value)}
		if factor != "" {
			x.Leverage = new(dec(factor))
		}
		return x
	}
	// 1,000,000 won in all: 400,000 plain, 200,000 at 2x (in dollars), 100,000 inverse, 300,000 cash.
	s := domain.Snapshot{
		Holdings: []domain.Holding{
			h(domain.MarketKR, domain.KRW, "005930", "400000", "1"),
			h(domain.MarketUS, domain.USD, "AGQ", "200", "2"),
			h(domain.MarketKR, domain.KRW, "252670", "100000", "-2"),
		},
		Items: []domain.Item{
			{Kind: domain.ItemCashKRW, Status: domain.ItemOK, Value: new(dec("300000"))},
			{Kind: domain.ItemCashUSD, Status: domain.ItemOK, Value: new(dec("0"))},
			{Kind: domain.ItemFX, Status: domain.ItemOK, Value: new(dec("1000"))},
		},
	}
	a := Compute(s, nil)
	m := a.MarketExposure
	if m.InvestedPct.String() != "70" || m.GrossPct.String() != "100" || m.NetPct.String() != "60" || m.Leveraged != 2 || len(m.Unknown) != 0 {
		t.Errorf("%+v", m)
	}
	// A dollar fund's leverage does not multiply its currency exposure.
	if got := a.CurrencyExposure.USDEffectivePct.String(); got != "20" {
		t.Errorf("USD exposure = %s, want 20", got)
	}
	for _, x := range a.Holdings {
		if want := map[string]string{"005930": "40", "AGQ": "40", "252670": "-20"}[x.Code]; x.ExposurePct.String() != want {
			t.Errorf("%s exposure = %s, want %s", x.Code, x.ExposurePct, want)
		}
	}

	s.Holdings[1].Leverage = nil
	a = Compute(s, nil)
	if m := a.MarketExposure; m.GrossPct != nil || m.NetPct != nil || len(m.Unknown) != 1 || m.Unknown[0] != "AGQ" || m.InvestedPct.String() != "70" {
		t.Errorf("an unknown factor must not count as 1: %+v", m)
	}
}
