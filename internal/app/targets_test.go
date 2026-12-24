package app

import (
	"errors"
	"strings"
	"testing"

	"github.com/shopspring/decimal"

	"github.com/1ncarnati0n/PBai_backEnd/internal/domain"
	"github.com/1ncarnati0n/PBai_backEnd/internal/marketdata/mock"
	"github.com/1ncarnati0n/PBai_backEnd/internal/storage/sqlite"
)

func newTargets(t *testing.T, p *mock.Provider) (*Targets, string) {
	t.Helper()
	r := newPrinciples(t, p)
	accounts, err := r.portfolio.Accounts(ctx)
	if err != nil {
		t.Fatal(err)
	}
	return NewTargets(r.store.(*sqlite.Store), r.portfolio, r), accounts[0].ID
}

func targets(pairs ...string) domain.Targets {
	t := domain.Targets{BandPct: decimal.NewFromInt(5)}
	for i := 0; i < len(pairs); i += 2 {
		t.Lines = append(t.Lines, domain.TargetLine{ID: pairs[i], Pct: decimal.RequireFromString(pairs[i+1])})
	}
	return t
}

func TestTargetsVersions(t *testing.T) {
	s, acc := newTargets(t, mock.New())
	v, err := s.Get(ctx, acc)
	if err != nil || v.Version != 0 || v.Targets != nil || v.Decision.State != Withheld {
		t.Fatalf("before a save: %+v, %v", v, err)
	}
	if v, err = s.Save(ctx, acc, 0, targets("sp500", "60", "cash", "40"), false); err != nil || v.Version != 1 {
		t.Fatalf("first save: %+v, %v", v, err)
	}
	if _, err := s.Save(ctx, acc, 0, targets("cash", "100"), false); !errors.Is(err, ErrConflict) {
		t.Errorf("an old base = %v", err)
	}
	v, err = s.Get(ctx, acc)
	if err != nil || v.Version != 1 || v.Lines[0].ID != "sp500" || !v.Lines[0].ValueKRW.Equal(decimal.NewFromInt(14_203_000)) {
		t.Errorf("read back: %+v, %v", v, err)
	}
	if _, err := s.Get(ctx, "none"); !errors.Is(err, ErrNotFound) {
		t.Errorf("unknown account = %v", err)
	}
}

func TestTargetsRefuseBadInput(t *testing.T) {
	s, acc := newTargets(t, mock.New())
	wide := targets("cash", "100")
	wide.BandPct = decimal.NewFromInt(51)
	for want, in := range map[string]domain.Targets{
		"지금은 90%입니다": targets("sp500", "50", "cash", "40"),
		"두 번":        targets("sp500", "50", "sp500", "50"),
		"알 수 없습니다":   targets("nothing", "100"),
		"sp500 묶음":   targets("US:VOO", "100"),  // held, joined by rule
		"US:NVDA 묶음": targets("US:NVDL", "100"), // not held, joined by rule
		"0% 이상이어야":   targets("sp500", "-10", "cash", "110"),
		"허용 폭":       wide,
	} {
		if _, err := s.Save(ctx, acc, 0, in, true); !errors.Is(err, ErrInvalid) || !strings.Contains(err.Error(), want) {
			t.Errorf("%s: %v", want, err)
		}
	}
}

func TestTargetsMeetTheCap(t *testing.T) {
	s, acc := newTargets(t, mock.New())
	save(t, s.principles, 0, answered(), false) // loss 5m at a 50% fall: 10m of risky assets, a cap of 25.71%
	_, err := s.Save(ctx, acc, 0, targets("sp500", "60", "cash", "40"), false)
	if !errors.Is(err, ErrNeedsConfirmation) || !strings.Contains(err.Error(), "60%") || !strings.Contains(err.Error(), "25.71%") {
		t.Fatalf("above the cap = %v", err)
	}
	v, err := s.Save(ctx, acc, 0, targets("sp500", "60", "cash", "40"), true)
	if err != nil || !v.Cap.Over {
		t.Fatalf("confirmed: %+v, %v", v.Cap, err)
	}
	// Already above the cap: nothing risky is bought, the money stays in cash.
	c, err := s.Contribute(ctx, acc, *won(1_000_000), FromDeposit)
	if err != nil || len(c.Contribution.Buys) != 0 || !c.Contribution.CashKRW.Equal(*won(1_000_000)) || !c.Contribution.HeldBackKRW.IsPositive() {
		t.Errorf("contribution = %+v, %v", c.Contribution, err)
	}
	if v, err = s.Save(ctx, acc, 1, targets("sp500", "20", "cash", "80"), false); err != nil || v.Cap.Over {
		t.Errorf("within the cap: %+v, %v", v.Cap, err)
	}
}

func TestContribute(t *testing.T) {
	s, acc := newTargets(t, mock.New())
	if c, err := s.Contribute(ctx, acc, *won(1000), FromDeposit); err != nil || c.Decision.State != Withheld || c.Contribution != nil {
		t.Errorf("without targets: %+v, %v", c, err)
	}
	if _, err := s.Save(ctx, acc, 0, targets("sp500", "50", "nasdaq100", "50"), false); err != nil {
		t.Fatal(err)
	}
	c, err := s.Contribute(ctx, acc, *won(1_000_000), FromDeposit)
	if err != nil || c.CapDecision.State != Withheld || len(c.Contribution.Buys) != 2 {
		t.Fatalf("%+v, %v", c, err)
	}
	if _, err := s.Contribute(ctx, acc, *won(6_580_000), FromCash); err != nil {
		t.Errorf("all of the cash: %v", err)
	}
	if _, err := s.Contribute(ctx, acc, *won(6_580_001), FromCash); !errors.Is(err, ErrInvalid) {
		t.Errorf("more than the cash = %v", err)
	}
	if _, err := s.Contribute(ctx, acc, decimal.Zero, FromDeposit); !errors.Is(err, ErrInvalid) {
		t.Errorf("nothing = %v", err)
	}
}

// Unknown cash withholds both; an estimated rate still shows the drift but hands out no amounts.
func TestTargetsFollowTheGate(t *testing.T) {
	for name, c := range map[string]struct {
		breaks func(*mock.Provider)
		drift  GateState
	}{
		"missing cash": {func(p *mock.Provider) { p.CashFails = map[domain.Currency]bool{domain.USD: true} }, Withheld},
		"fallback fx":  {func(p *mock.Provider) { p.FxFails = true }, Estimated},
	} {
		m := mock.New()
		c.breaks(m)
		s, acc := newTargets(t, m)
		v, err := s.Save(ctx, acc, 0, targets("sp500", "60", "cash", "40"), false)
		if err != nil || v.Decision.State != c.drift || (len(v.Lines) == 0) != (c.drift == Withheld) {
			t.Errorf("%s: %+v, %v", name, v, err)
		}
		for _, from := range []string{FromDeposit, FromCash} {
			if g, err := s.Contribute(ctx, acc, *won(1000), from); err != nil || g.Decision.State != Withheld || g.Contribution != nil {
				t.Errorf("%s: contribution %+v, %v", name, g, err)
			}
		}
	}
}
