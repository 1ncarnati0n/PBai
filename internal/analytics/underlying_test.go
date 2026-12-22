package analytics

import (
	"testing"

	"github.com/shopspring/decimal"

	"github.com/1ncarnati0n/PBai_backEnd/internal/classify"
	"github.com/1ncarnati0n/PBai_backEnd/internal/domain"
)

func TestGroupByUnderlying(t *testing.T) {
	kr, us := domain.MarketKR, domain.MarketUS
	h := func(m domain.Market, code, name, value, factor string) domain.Holding {
		x := domain.Holding{Market: m, Currency: m.Currency(), Code: code, Name: name, Evaluation: decimal.RequireFromString(value)}
		if factor != "" {
			x.Leverage = new(decimal.RequireFromString(factor))
		}
		return x
	}
	val := func(s string) *decimal.Decimal { return new(decimal.RequireFromString(s)) }
	// 1,000 won in all with 200 cash, at one won to the dollar.
	a := Compute(domain.Snapshot{
		Holdings: []domain.Holding{
			h(kr, "144600", "KODEX 은선물(H)", "300", "1"), h(us, "AGQ", "AGQ", "100", "2"), h(us, "ZSL", "ZSL", "50", "-2"),
			h(us, "RGTI", "리게티 컴퓨팅", "100", "1"), h(us, "RGTU", "RGTU", "50", "2"),
			h(us, "NVDL", "NVDL", "50", "2"), h(us, "CLSE", "CLSE", "150", ""),
		},
		Items: []domain.Item{
			{Kind: domain.ItemCashKRW, Status: domain.ItemOK, Value: val("200")}, {Kind: domain.ItemCashUSD, Status: domain.ItemOK, Value: val("0")},
			{Kind: domain.ItemFX, Status: domain.ItemOK, Value: val("1")},
		},
	}, nil)
	groups := func(manual map[classify.Key]string) map[string]UnderlyingGroup {
		out := map[string]UnderlyingGroup{}
		for _, g := range GroupByUnderlying(a, manual).Groups {
			out[g.ID] = g
		}
		return out
	}

	u := GroupByUnderlying(a, nil)
	if u.Groups[0].ID != "silver" {
		t.Errorf("largest first: %+v", u.Groups)
	}
	g := groups(nil)
	if len(g) != 4 {
		t.Errorf("groups = %+v", g)
	}
	if s := g["silver"]; s.Label != "은" || s.WeightPct.String() != "45" || s.GrossPct.String() != "60" || s.NetPct.String() != "40" || len(s.Members) != 3 || s.Members[0].Basis != "rule" {
		t.Errorf("silver = %+v", s)
	}
	if r := g["US:RGTI"]; r.Label != "리게티 컴퓨팅" || r.GrossPct.String() != "20" || len(r.Members) != 2 {
		t.Errorf("a fund on a held share joins it: %+v", r)
	}
	if n := g["US:NVDA"]; n.Label != "NVDA" || n.GrossPct.String() != "10" {
		t.Errorf("a share followed but not held: %+v", n)
	}
	if c := g["US:CLSE"]; c.GrossPct != nil || c.NetPct != nil || c.WeightPct.String() != "15" || c.Members[0].Basis != "self" {
		t.Errorf("an unknown factor must stay unknown: %+v", c)
	}

	key := func(code string) classify.Key { return classify.KeyOf(us, code) }
	// Moving the share takes its fund along; a security can be set apart by hand.
	g = groups(map[classify.Key]string{key("RGTI"): "bitcoin", key("AGQ"): "US:AGQ"})
	if len(g["bitcoin"].Members) != 2 || g["US:AGQ"].Members[0].Basis != "manual" || len(g["silver"].Members) != 2 {
		t.Errorf("manual = %+v", g)
	}
	// Two securities pointing at each other are one group.
	g = groups(map[classify.Key]string{key("CLSE"): "US:NVDL", key("NVDL"): "US:CLSE"})
	if len(g["US:CLSE"].Members) != 2 {
		t.Errorf("loop = %+v", g)
	}
}
