package app

import (
	"testing"

	"github.com/shopspring/decimal"

	"github.com/1ncarnati0n/PBai_backEnd/internal/analytics"
	"github.com/1ncarnati0n/PBai_backEnd/internal/domain"
	"github.com/1ncarnati0n/PBai_backEnd/internal/marketdata/mock"
)

// Unknown cash makes every weight partial, so limits must not be judged on it.
// An estimated rate still judges; the gate marks the result.
func TestConcentrationFollowsTheGate(t *testing.T) {
	for name, c := range map[string]struct {
		change func(*mock.Provider)
		want   analytics.ConcentrationState
		gate   GateState
	}{
		"complete":  {func(*mock.Provider) {}, analytics.LimitsChecked, Allowed},
		"no cash":   {func(p *mock.Provider) { p.CashFails = map[domain.Currency]bool{domain.USD: true} }, analytics.LimitsWithheld, Withheld},
		"estimated": {func(p *mock.Provider) { p.FxFails = true }, analytics.LimitsChecked, Estimated},
	} {
		p := mock.New()
		c.change(p)
		s, _, id := newService(t, p)
		if err := s.SetConcentrationLimit(ctx, domain.DefaultLimit, decimal.NewFromInt(10)); err != nil {
			t.Fatal(err)
		}
		v := must(t)(s.Capture(ctx, id))
		if v.Concentration.State != c.want || v.Gates.RuleWarnings.State != c.gate || (len(v.Concentration.Breaches) > 0) != (c.want == analytics.LimitsChecked) {
			t.Errorf("%s: %+v, gate %s", name, v.Concentration, v.Gates.RuleWarnings.State)
		}
	}
}
