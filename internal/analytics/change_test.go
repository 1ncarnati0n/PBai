package analytics

import (
	"testing"

	"github.com/shopspring/decimal"

	"github.com/1ncarnati0n/PBai_backEnd/internal/domain"
)

func TestComputeChange(t *testing.T) {
	dec := decimal.RequireFromString
	hold := func(m domain.Market, code, qty, price, cost string) domain.Holding {
		q := dec(qty)
		return domain.Holding{Market: m, Code: code, Name: code, Currency: m.Currency(), Quantity: q, LastPrice: dec(price),
			Evaluation: q.Mul(dec(price)), Purchase: dec(cost), Leverage: new(dec("1"))}
	}
	side := func(krw, usd, fx string, hs ...domain.Holding) Side {
		item := func(k domain.ItemKind, v string) domain.Item {
			return domain.Item{Kind: k, Status: domain.ItemOK, Value: new(dec(v))}
		}
		s := domain.Snapshot{Holdings: hs, Items: []domain.Item{item(domain.ItemCashKRW, krw), item(domain.ItemCashUSD, usd), item(domain.ItemFX, fx)}}
		a := Compute(s, nil)
		return Side{s, a, GroupByUnderlying(a, nil).Groups}
	}
	kr, us := domain.MarketKR, domain.MarketUS
	from := side("100000", "10", "1000",
		hold(kr, "005930", "10", "1000", "9000"),
		hold(us, "NVDA", "3", "7", "20"),
		hold(us, "RGTU", "100", "1", "900"), // 10:1 reverse split below, and up 10%
		hold(us, "MSFT", "1", "50", "40"),   // sold in full
		hold(kr, "000660", "1", "500", "400"),
	)
	to := side("90000", "60", "1100",
		hold(kr, "005930", "15", "1200", "15000"), // 5 bought
		hold(us, "NVDA", "3", "8", "20"),
		hold(us, "RGTU", "10", "11", "900"),
		hold(kr, "035420", "2", "2000", "4000"),
		hold(kr, "000660", "1", "500", "400"),
	)
	c := ComputeChange(from, to)
	want := map[string][5]string{ // status, change, price, fx, trade
		"005930": {"held", "8000", "2000", "0", "6000"},
		"NVDA":   {"held", "5400", "3000", "2400", "0"},
		"RGTU":   {"restated", "21000", "10000", "11000", "0"},
		"MSFT":   {"sold", "-50000", "0", "5000", "-55000"},
		"035420": {"new", "4000", "0", "0", "4000"},
	}
	if len(c.Holdings) != len(want) || c.Holdings[0].Code != "MSFT" {
		t.Errorf("holdings = %+v", c.Holdings)
	}
	for _, h := range c.Holdings {
		got := [5]string{h.Status, h.ChangeKRW.String(), h.PriceKRW.String(), h.FxKRW.String(), h.TradeKRW.String()}
		if got != want[h.Code] {
			t.Errorf("%s = %v, want %v", h.Code, got, want[h.Code])
		}
	}
	// Dollar cash of 10 also gained 100 won each.
	if c.PriceKRW.String() != "15000" || c.FxKRW.String() != "19400" {
		t.Errorf("price %s fx %s", c.PriceKRW, c.FxKRW)
	}
	if !c.PriceKRW.Add(c.FxKRW).Add(c.OtherKRW).Equal(c.TotalKRW) || !c.FromTotalKRW.Add(c.TotalKRW).Equal(c.ToTotalKRW) {
		t.Errorf("parts do not add up: %+v", c)
	}
	for _, u := range c.Underlyings {
		if u.ID == "US:MSFT" && (u.ToPct == nil || !u.ToPct.IsZero()) || u.ID == "KR:035420" && (u.FromPct == nil || !u.FromPct.IsZero()) {
			t.Errorf("not held is 0, not unknown: %+v", u)
		}
	}
	// Nothing moved: nothing listed, no rounding rest.
	if c := ComputeChange(from, from); len(c.Holdings) != 0 || !c.TotalKRW.IsZero() || !c.OtherKRW.IsZero() {
		t.Errorf("same snapshot: %+v", c)
	}
	// An unknown factor is not a move from or to 0.
	odd := hold(us, "NVDA", "3", "8", "20")
	odd.Leverage = nil
	if u := ComputeChange(from, side("1", "1", "1000", odd)).Underlyings[0]; u.ID != "US:NVDA" || u.ChangePct != nil || u.ToPct != nil || u.FromPct == nil {
		t.Errorf("unknown factor: %+v", u)
	}
}
