package app

import (
	"errors"
	"path/filepath"
	"strings"
	"testing"
	"time"

	"github.com/shopspring/decimal"

	"github.com/1ncarnati0n/PBai_backEnd/internal/domain"
	"github.com/1ncarnati0n/PBai_backEnd/internal/marketdata/mock"
	"github.com/1ncarnati0n/PBai_backEnd/internal/storage/sqlite"
)

func won(n int64) *decimal.Decimal { v := decimal.NewFromInt(n); return &v }

// answered is a full set of principles without any outside account.
func answered() domain.Principles {
	p := domain.DefaultPrinciples()
	p.MonthlyEssentialKRW, p.NearTermGoalsKRW, p.MaxLossKRW = won(1_000_000), won(0), won(5_000_000)
	for i := range p.OutsideAccounts {
		p.OutsideAccounts[i].Held = domain.HeldNone
	}
	return p
}

func newPrinciples(t *testing.T, p *mock.Provider) *Principles {
	t.Helper()
	port, _, id := newService(t, p)
	must(t)(port.Capture(ctx, id))
	s := NewPrinciples(port.store.(*sqlite.Store), port)
	s.now = func() time.Time { return time.Date(2026, 12, 24, 3, 0, 0, 0, time.UTC) }
	return s
}

func save(t *testing.T, s *Principles, base int64, p domain.Principles, confirmed bool) PrinciplesView {
	t.Helper()
	v, err := s.Save(ctx, base, p, confirmed)
	if err != nil {
		t.Fatal(err)
	}
	return v
}

func TestPrinciplesGate(t *testing.T) {
	for name, c := range map[string]struct {
		provider func(*mock.Provider)
		change   func(*domain.Principles)
		state    GateState
		reason   string
	}{
		"complete":     {nil, func(*domain.Principles) {}, Allowed, ""},
		"no loss":      {nil, func(p *domain.Principles) { p.MaxLossKRW = nil }, Estimated, "감당할 손실액"},
		"no costs":     {nil, func(p *domain.Principles) { p.MonthlyEssentialKRW = nil }, Withheld, "월 필수 생활비"},
		"no goals":     {nil, func(p *domain.Principles) { p.NearTermGoalsKRW = nil }, Withheld, "3년 안에"},
		"unknown IRP":  {nil, func(p *domain.Principles) { p.OutsideAccounts[2].Held = domain.HeldUnknown }, Withheld, "IRP"},
		"empty IRP":    {nil, func(p *domain.Principles) { p.OutsideAccounts[2].Held = domain.HeldYes }, Withheld, "IRP"},
		"missing cash": {func(p *mock.Provider) { p.CashFails = map[domain.Currency]bool{domain.USD: true} }, func(*domain.Principles) {}, Withheld, "USD"},
		"fallback fx":  {func(p *mock.Provider) { p.FxFails = true }, func(*domain.Principles) {}, Estimated, "환율"},
	} {
		m := mock.New()
		if c.provider != nil {
			c.provider(m)
		}
		p := answered()
		c.change(&p)
		a, err := newPrinciples(t, m).Assess(ctx, p)
		if err != nil {
			t.Fatal(name, err)
		}
		if a.Decision.State != c.state || !strings.Contains(a.Decision.Reason, c.reason) || (a.RiskCap == nil) != (c.state == Withheld) {
			t.Errorf("%s: %+v, cap %v", name, a.Decision, a.RiskCap)
		}
	}
}

func TestOutsideAccountsCount(t *testing.T) {
	s, p := newPrinciples(t, mock.New()), answered()
	before, _ := s.Assess(ctx, p)
	p.OutsideAccounts[2] = domain.OutsideAccount{Kind: domain.OutsideIRP, Held: domain.HeldYes, TotalKRW: won(10_000_000), RiskyKRW: won(6_000_000), AsOf: "2026-12-01", NeededBefore55: domain.HeldNone}
	after, err := s.Assess(ctx, p)
	if err != nil {
		t.Fatal(err)
	}
	if d := after.RiskCap.AssetsKRW.Sub(before.RiskCap.AssetsKRW); !d.Equal(*won(10_000_000)) {
		t.Errorf("assets grew by %s", d)
	}
	if d := after.RiskCap.RiskyKRW.Sub(before.RiskCap.RiskyKRW); !d.Equal(*won(6_000_000)) {
		t.Errorf("risky grew by %s", d)
	}
}

// Defaults without a save; versions add up and survive a restart.
func TestPrinciplesVersions(t *testing.T) {
	path := filepath.Join(t.TempDir(), "pbai.db")
	open := func() *Principles {
		db, _, err := sqlite.Open(ctx, path)
		if err != nil {
			t.Fatal(err)
		}
		t.Cleanup(func() { db.Close() })
		store, err := sqlite.NewStore(ctx, db, "mock")
		if err != nil {
			t.Fatal(err)
		}
		return NewPrinciples(store, NewPortfolio(nil, store))
	}
	s := open()
	v, err := s.Get(ctx)
	if err != nil || v.Version != 0 || v.SavedAt != nil || v.Assessment.Decision.State != Withheld || v.Principles.EmergencyMonths != 3 || !v.Principles.CrashPct.Equal(decimal.NewFromInt(50)) {
		t.Fatalf("first run: %+v, %v", v, err)
	}
	save(t, s, 0, v.Principles, false) // skipping saves the suggested values as they are
	p := answered()
	save(t, s, 1, p, false)
	if _, err := s.Save(ctx, 1, p, false); !errors.Is(err, ErrConflict) {
		t.Errorf("stale base: %v", err)
	}
	s = open()
	history, err := s.History(ctx)
	if err != nil || len(history) != 2 || history[0].Version != 2 || history[1].Principles.MonthlyEssentialKRW != nil {
		t.Errorf("history: %+v, %v", history, err)
	}
	if v, _ := s.Get(ctx); v.Version != 2 || !v.Principles.MaxLossKRW.Equal(*won(5_000_000)) {
		t.Errorf("after reopening: %+v", v)
	}
}

func TestRaisingTheCapNeedsConfirmation(t *testing.T) {
	refused := func(t *testing.T, s *Principles, base int64, p domain.Principles) {
		t.Helper()
		if _, err := s.Save(ctx, base, p, false); !errors.Is(err, ErrNeedsConfirmation) {
			t.Errorf("err = %v, want confirmation", err)
		}
	}
	s := newPrinciples(t, mock.New())
	p := answered()
	save(t, s, 0, p, false)

	lower := p
	lower.MaxLossKRW = won(4_000_000)
	save(t, s, 1, lower, false)
	refused(t, s, 2, p)
	// Blanking a field and filling it again is still a raise.
	blank := lower
	blank.MonthlyEssentialKRW = nil
	save(t, s, 2, blank, false)
	refused(t, s, 3, p)
	save(t, s, 3, p, true)
	// So is asking not to be asked, once.
	quiet := p
	quiet.ConfirmCapRaises = false
	refused(t, s, 4, quiet)
	save(t, s, 4, quiet, true)
	quiet.MaxLossKRW = won(9_000_000)
	save(t, s, 5, quiet, false)

	// With no cap to compare, the direction of the change decides.
	s = newPrinciples(t, &mock.Provider{CashFails: map[domain.Currency]bool{domain.KRW: true}})
	save(t, s, 0, lower, false)
	refused(t, s, 1, p)
}

func TestTaxRooms(t *testing.T) {
	s, p := newPrinciples(t, mock.New()), answered()
	if a, _ := s.Assess(ctx, p); len(a.TaxRooms) != 0 {
		t.Errorf("no accounts: %+v", a.TaxRooms)
	}
	pay := func(i int, amount int64, asOf string) {
		p.OutsideAccounts[i].Held, p.OutsideAccounts[i].ContributedKRW, p.OutsideAccounts[i].AsOf = domain.HeldYes, won(amount), asOf
	}
	rooms := func() map[string]string {
		a, err := s.Assess(ctx, p)
		if err != nil {
			t.Fatal(err)
		}
		out := map[string]string{}
		for _, r := range a.TaxRooms {
			out[r.ID] = "?"
			if r.RoomKRW != nil {
				out[r.ID] = r.RoomKRW.String()
			}
		}
		return out
	}
	// 8M in pension savings counts for 6M of the joint 9M.
	pay(1, 8_000_000, "2026-12-01")
	pay(2, 1_000_000, "2026-12-01")
	if got := rooms(); got["pension_savings"] != "0" || got["pension_total"] != "2000000" {
		t.Errorf("rooms = %v", got)
	}
	// Last year's payments say nothing about this year.
	pay(2, 1_000_000, "2025-12-31")
	if got := rooms(); got["pension_savings"] != "0" || got["pension_total"] != "?" {
		t.Errorf("stale payments = %v", got)
	}
}

func TestPrinciplesRefusesBadInput(t *testing.T) {
	s := newPrinciples(t, mock.New())
	for name, change := range map[string]func(*domain.Principles){
		"fraction of a won": func(p *domain.Principles) { v := decimal.RequireFromString("1.5"); p.MaxLossKRW = &v },
		"negative":          func(p *domain.Principles) { p.MaxLossKRW = won(-1) },
		"crash of zero":     func(p *domain.Principles) { p.CrashPct = decimal.Zero },
		"satellite 101":     func(p *domain.Principles) { p.SatelliteMaxPct = decimal.NewFromInt(101) },
		"kind missing":      func(p *domain.Principles) { p.OutsideAccounts = p.OutsideAccounts[:3] },
		"kind twice":        func(p *domain.Principles) { p.OutsideAccounts[0].Kind = domain.OutsideIRP },
		"amount undated": func(p *domain.Principles) {
			p.OutsideAccounts[0].Held, p.OutsideAccounts[0].TotalKRW = domain.HeldYes, won(1)
		},
		"tomorrow":    func(p *domain.Principles) { p.OutsideAccounts[0].AsOf = "2026-12-25" },
		"no such day": func(p *domain.Principles) { p.OutsideAccounts[0].AsOf = "2026-02-30" },
		"risky above total": func(p *domain.Principles) {
			p.OutsideAccounts[0].TotalKRW, p.OutsideAccounts[0].RiskyKRW, p.OutsideAccounts[0].AsOf = won(1), won(2), "2026-12-01"
		},
	} {
		p := answered()
		change(&p)
		if _, err := s.Save(ctx, 0, p, true); !errors.Is(err, ErrInvalid) || strings.Contains(err.Error(), "%!") {
			t.Errorf("%s: err = %v", name, err)
		}
	}
}
