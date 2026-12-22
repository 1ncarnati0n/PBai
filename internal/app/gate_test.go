package app

import (
	"strings"
	"testing"

	"github.com/shopspring/decimal"

	"github.com/1ncarnati0n/PBai_backEnd/internal/domain"
	"github.com/1ncarnati0n/PBai_backEnd/internal/marketdata/mock"
)

// The gate as a client sees it: capture through the service, per failure scenario.
func TestGate(t *testing.T) {
	usdFails := map[domain.Currency]bool{domain.USD: true}
	for name, c := range map[string]struct {
		set             func(*mock.Provider)
		strict, lenient GateState
		notices         int
	}{
		"complete":       {func(*mock.Provider) {}, Allowed, Allowed, 0},
		"real zero cash": {func(p *mock.Provider) { p.CashAmount = map[domain.Currency]decimal.Decimal{domain.USD: decimal.Zero} }, Allowed, Allowed, 0},
		"estimated rate": {func(p *mock.Provider) { p.FxFails = true }, Withheld, Estimated, 1},
		"missing cash":   {func(p *mock.Provider) { p.CashFails = usdFails }, Withheld, Withheld, 1},
		"both":           {func(p *mock.Provider) { p.CashFails, p.FxFails = usdFails, true }, Withheld, Withheld, 2},
	} {
		t.Run(name, func(t *testing.T) {
			p := mock.New()
			c.set(p)
			s, _, acc := newService(t, p)
			v := must(t)(s.Capture(ctx, acc))
			if len(v.Quality.Notices) != c.notices {
				t.Fatalf("notices = %q", v.Quality.Notices)
			}
			// The reason is the notices the screen already shows, word for word.
			reason := strings.Join(v.Quality.Notices, "\n")
			strict, lenient := Decision{c.strict, reason}, Decision{c.lenient, reason}
			want := Gates{ContributionGuidance: strict, PeriodChange: strict, StrategyRun: strict, RuleWarnings: lenient, CashPlans: lenient}
			if v.Gates != want {
				t.Errorf("gates = %+v\nwant %+v", v.Gates, want)
			}
		})
	}
}

func TestGateDuplicateCash(t *testing.T) {
	q := domain.QualityOf(domain.Snapshot{Items: []domain.Item{
		{Kind: domain.ItemCashKRW, Status: domain.ItemDuplicate},
		{Kind: domain.ItemCashUSD, Status: domain.ItemOK, Value: &decimal.Zero},
	}}, domain.FxFetched)
	if g := Gate(q); g.CashPlans.State != Withheld || g.CashPlans.Reason == "" {
		t.Errorf("duplicate cash: %+v", g.CashPlans)
	}
}
