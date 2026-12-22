package analytics

import (
	"testing"

	"github.com/shopspring/decimal"

	"github.com/1ncarnati0n/PBai_backEnd/internal/classify"
	"github.com/1ncarnati0n/PBai_backEnd/internal/domain"
)

func TestCheckConcentration(t *testing.T) {
	dec := decimal.RequireFromString
	group := func(id, gross string) UnderlyingGroup {
		g := UnderlyingGroup{ID: id, Label: id}
		if gross != "" {
			g.GrossPct = new(dec(gross))
		}
		return g
	}
	u := Underlyings{
		Groups:  []UnderlyingGroup{group("silver", "63.36"), group("sp500", "30"), group("gold", "20"), group("US:CLSE", "")},
		Choices: []classify.Asset{{ID: "sp500"}, {ID: "gold"}, {ID: "silver"}, {ID: "US:CLSE"}},
	}
	type limits = map[string]decimal.Decimal

	c := CheckConcentration(u, limits{domain.DefaultLimit: dec("20"), "sp500": dec("50")}, false)
	if c.State != LimitsChecked || len(c.Breaches) != 1 || c.Breaches[0].Underlying != "silver" || c.Breaches[0].OverPct.String() != "43.36" {
		t.Errorf("exactly at the limit is within it, and an own limit wins: %+v", c)
	}
	if len(c.Unchecked) != 1 || c.Unchecked[0].Underlying != "US:CLSE" || len(c.Limits) != 1 {
		t.Errorf("an unknown factor cannot be judged: %+v", c)
	}
	// Without a default only the underlyings with a limit are judged.
	c = CheckConcentration(u, limits{"gold": dec("10")}, false)
	if c.Default != nil || len(c.Breaches) != 1 || c.Breaches[0].Underlying != "gold" || len(c.Unchecked) != 0 {
		t.Errorf("own limit only: %+v", c)
	}
	if c = CheckConcentration(u, nil, true); c.State != LimitsNone {
		t.Errorf("no limits: %+v", c)
	}
	if c = CheckConcentration(u, limits{domain.DefaultLimit: dec("1")}, true); c.State != LimitsWithheld || len(c.Breaches) != 0 {
		t.Errorf("withheld: %+v", c)
	}
}
