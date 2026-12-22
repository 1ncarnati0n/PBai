package app

import (
	"context"
	"encoding/json"
	"errors"
	"path/filepath"
	"reflect"
	"sync"
	"testing"
	"testing/synctest"
	"time"

	"github.com/shopspring/decimal"

	"github.com/1ncarnati0n/PBai_backEnd/internal/analytics"
	"github.com/1ncarnati0n/PBai_backEnd/internal/domain"
	"github.com/1ncarnati0n/PBai_backEnd/internal/marketdata"
	"github.com/1ncarnati0n/PBai_backEnd/internal/marketdata/mock"
	"github.com/1ncarnati0n/PBai_backEnd/internal/storage/sqlite"
)

var ctx = context.Background()

// counting counts provider reads; before, when set, runs inside each one.
type counting struct {
	marketdata.AccountReader
	mu     sync.Mutex
	reads  int
	before func()
}

func (c *counting) Read(ctx context.Context, ref string) (domain.Snapshot, error) {
	c.mu.Lock()
	c.reads++
	c.mu.Unlock()
	if c.before != nil {
		c.before()
	}
	return c.AccountReader.Read(ctx, ref)
}

func newStore(t *testing.T) *sqlite.Store {
	t.Helper()
	db, _, err := sqlite.Open(ctx, filepath.Join(t.TempDir(), "pbai.db"))
	if err != nil {
		t.Fatal(err)
	}
	t.Cleanup(func() { db.Close() })
	s, err := sqlite.NewStore(ctx, db, "mock")
	if err != nil {
		t.Fatal(err)
	}
	return s
}

func newService(t *testing.T, p *mock.Provider) (*Portfolio, *counting, string) {
	t.Helper()
	c := &counting{AccountReader: p}
	s := NewPortfolio(c, newStore(t))
	if err := s.RegisterAccounts(ctx); err != nil {
		t.Fatal(err)
	}
	accounts, err := s.Accounts(ctx)
	if err != nil || len(accounts) != 1 {
		t.Fatalf("accounts = %v, %v", accounts, err)
	}
	return s, c, accounts[0].ID
}

func must(t *testing.T) func(PortfolioView, error) PortfolioView {
	return func(v PortfolioView, err error) PortfolioView {
		t.Helper()
		if err != nil {
			t.Fatal(err)
		}
		return v
	}
}

func mustJSON(t *testing.T, v any) string {
	t.Helper()
	b, err := json.Marshal(v)
	if err != nil {
		t.Fatal(err)
	}
	return string(b)
}

func check(t *testing.T, step string, v PortfolioView, snapshot, usdPct string) {
	t.Helper()
	if v.TotalKRW.String() != "38883100" || v.CurrencyExposure.USDEffectivePct.String() != usdPct {
		t.Errorf("%s: total %s, USD exposure %s; want 38883100, %s", step, v.TotalKRW, v.CurrencyExposure.USDEffectivePct, usdPct)
	}
	if v.SnapshotID != snapshot {
		t.Errorf("%s: snapshot changed to %s", step, v.SnapshotID)
	}
	for _, h := range v.Holdings {
		if h.Code == "360750" && h.Quantity.String() != "320" {
			t.Errorf("%s: 360750 quantity = %s", step, h.Quantity)
		}
	}
}

var (
	hedged   = domain.AssignedClassification{Market: domain.MarketKR, Code: "360750", AssetClass: domain.KRListedGlobalETF, FxExposure: domain.KRWHedgedGlobal}
	unhedged = domain.AssignedClassification{Market: domain.MarketKR, Code: "360750", AssetClass: domain.KRListedGlobalETF, FxExposure: domain.KRWUnhedgedGlobal}
)

// ARCHITECTURE §9-2 acceptance (user-flows task A): one capture, then only reads.
func TestTaskA(t *testing.T) {
	s, provider, acc := newService(t, mock.New())
	id := must(t)(s.Capture(ctx, acc)).SnapshotID

	check(t, "as recorded", must(t)(s.Latest(ctx, acc)), id, "70.58")

	v := must(t)(s.Snapshot(ctx, id, []domain.AssignedClassification{hedged}))
	check(t, "assumed hedged", v, id, "53.59")
	if !reflect.DeepEqual(v.Assumptions, []domain.AssignedClassification{hedged}) {
		t.Errorf("assumptions not echoed: %v", v.Assumptions)
	}
	check(t, "assumption dropped", must(t)(s.Snapshot(ctx, id, nil)), id, "70.58")

	if _, err := s.Classify(ctx, hedged); err != nil {
		t.Fatal(err)
	}
	v = must(t)(s.Latest(ctx, acc))
	check(t, "manual hedged", v, id, "53.59")
	if !reflect.DeepEqual(v.Manual, []domain.AssignedClassification{hedged}) {
		t.Errorf("manual = %v", v.Manual)
	}
	v = must(t)(s.Snapshot(ctx, id, []domain.AssignedClassification{unhedged}))
	check(t, "assumption over manual", v, id, "70.58")
	if len(v.Manual) != 0 {
		t.Errorf("a replaced manual classification is still listed: %v", v.Manual)
	}
	if err := s.Unclassify(ctx, domain.MarketKR, "360750"); err != nil {
		t.Fatal(err)
	}
	check(t, "manual removed", must(t)(s.Latest(ctx, acc)), id, "70.58")

	if provider.reads != 1 {
		t.Errorf("provider read %d times, want 1", provider.reads)
	}
}

// Storing must not blur failed, zero, duplicate and estimated values.
func TestStoredSnapshotComputesTheSame(t *testing.T) {
	dup := func(s domain.Snapshot) domain.Snapshot {
		s.Items[0] = domain.Item{Kind: domain.ItemCashKRW, Status: domain.ItemDuplicate, Detail: "more than one entry"}
		return s
	}
	same := func(s domain.Snapshot) domain.Snapshot { return s }
	for name, tc := range map[string]struct {
		set    func(*mock.Provider)
		change func(domain.Snapshot) domain.Snapshot
	}{
		"complete":     {func(*mock.Provider) {}, same},
		"USD cash":     {func(p *mock.Provider) { p.CashFails = map[domain.Currency]bool{domain.USD: true} }, same},
		"zero KRW":     {func(p *mock.Provider) { p.CashAmount = map[domain.Currency]decimal.Decimal{domain.KRW: decimal.Zero} }, same},
		"fallback fx":  {func(p *mock.Provider) { p.Fx = decimal.RequireFromString("1387.35"); p.FxFails = true }, same},
		"duplicate KR": {func(*mock.Provider) {}, dup},
	} {
		t.Run(name, func(t *testing.T) {
			p := mock.New()
			tc.set(p)
			s, _, acc := newService(t, p)
			snap, err := p.Read(ctx, "1")
			if err != nil {
				t.Fatal(err)
			}
			snap = tc.change(snap)
			snap.ID, snap.AccountID, snap.AccountMasked = "s1", acc, "1234***8901"
			snap.CapturedAt = time.Date(2026, 12, 22, 1, 2, 3, 0, time.UTC)
			if err := s.store.AddSnapshot(ctx, snap); err != nil {
				t.Fatal(err)
			}
			got, want := must(t)(s.Latest(ctx, acc)).Analytics, analytics.Compute(snap, nil)
			if g, w := mustJSON(t, got), mustJSON(t, want); g != w {
				t.Errorf("stored:\n%s\nfresh:\n%s", g, w)
			}
		})
	}
}

func TestOverlappingCapturesShareOneRead(t *testing.T) {
	s, provider, acc := newService(t, mock.New())
	synctest.Test(t, func(t *testing.T) {
		release := make(chan struct{})
		provider.before = func() { <-release }
		// The caller that starts the read gives up; the others must still get it.
		first, giveUp := context.WithCancel(context.Background())
		var wg sync.WaitGroup
		wg.Go(func() {
			if _, err := s.Capture(first, acc); !errors.Is(err, context.Canceled) {
				t.Errorf("first caller: err = %v", err)
			}
		})
		synctest.Wait()
		ids := make([]string, 4)
		for i := range ids {
			wg.Go(func() {
				v, err := s.Capture(context.Background(), acc)
				if err != nil {
					t.Error(err)
				}
				ids[i] = v.SnapshotID
			})
		}
		synctest.Wait()
		giveUp()
		synctest.Wait()
		close(release)
		wg.Wait()
		for _, id := range ids {
			if id == "" || id != ids[0] {
				t.Errorf("snapshot ids = %v, want one", ids)
			}
		}
	})
	if provider.reads != 1 {
		t.Errorf("provider read %d times, want 1", provider.reads)
	}
}

func TestLatestFollowsCaptureTime(t *testing.T) {
	s, _, acc := newService(t, mock.New())
	// Whole second, then half a second later: trimmed fractions would sort the wrong way.
	base := time.Date(2026, 12, 22, 0, 0, 0, 0, time.UTC)
	s.now = func() time.Time { return base }
	must(t)(s.Capture(ctx, acc))
	s.now = func() time.Time { return base.Add(500 * time.Millisecond) }
	second := must(t)(s.Capture(ctx, acc))
	if got := must(t)(s.Latest(ctx, acc)); got.SnapshotID != second.SnapshotID || !got.AsOf.Equal(second.AsOf) {
		t.Errorf("latest = %s at %s, want %s at %s", got.SnapshotID, got.AsOf, second.SnapshotID, second.AsOf)
	}
}

func TestAccountsStaySeparate(t *testing.T) {
	s, _, first := newService(t, mock.New())
	if err := s.store.AddAccount(ctx, domain.Account{ID: "other", ProviderRef: "2", Masked: "9***9", CreatedAt: s.now()}); err != nil {
		t.Fatal(err)
	}
	must(t)(s.Capture(ctx, first))
	if _, err := s.Latest(ctx, "other"); !errors.Is(err, ErrNotFound) {
		t.Errorf("other account sees a snapshot: %v", err)
	}
}

func TestRegisterTwiceKeepsTheAccountID(t *testing.T) {
	s, _, acc := newService(t, mock.New())
	if err := s.RegisterAccounts(ctx); err != nil {
		t.Fatal(err)
	}
	if got, _ := s.Accounts(ctx); len(got) != 1 || got[0].ID != acc {
		t.Errorf("accounts = %v", got)
	}
}

func TestRejectedClassifications(t *testing.T) {
	s, _, acc := newService(t, mock.New())
	id := must(t)(s.Capture(ctx, acc)).SnapshotID
	kr := func(c domain.AssetClass, fx domain.FxExposure) domain.AssignedClassification {
		return domain.AssignedClassification{Market: domain.MarketKR, Code: "360750", AssetClass: c, FxExposure: fx}
	}
	for name, c := range map[string]domain.AssignedClassification{
		"US class on KR": kr(domain.USETF, domain.USDDirect),
		"cash class":     kr(domain.KRWCash, domain.KRWPure),
		"contradiction":  kr(domain.KREquity, domain.USDDirect),
		"no code":        {Market: domain.MarketKR, Code: " ", AssetClass: domain.KREquity, FxExposure: domain.KRWPure},
	} {
		if _, err := s.Classify(ctx, c); !errors.Is(err, ErrInvalid) {
			t.Errorf("%s: saved, err = %v", name, err)
		}
		if _, err := s.Snapshot(ctx, id, []domain.AssignedClassification{c}); !errors.Is(err, ErrInvalid) {
			t.Errorf("%s: assumed, err = %v", name, err)
		}
	}
	notHeld := hedged
	notHeld.Code = "999999"
	for name, list := range map[string][]domain.AssignedClassification{"not held": {notHeld}, "twice": {hedged, unhedged}} {
		if _, err := s.Snapshot(ctx, id, list); !errors.Is(err, ErrInvalid) {
			t.Errorf("%s: err = %v", name, err)
		}
	}
}

// Without a provider stored snapshots stay readable; only capturing is refused.
func TestNoProvider(t *testing.T) {
	s := NewPortfolio(nil, newStore(t))
	if _, err := s.Current(ctx); !errors.Is(err, ErrUnavailable) {
		t.Errorf("empty database: err = %v", err)
	}
	with, _, acc := newService(t, mock.New())
	must(t)(with.Capture(ctx, acc))
	with.provider = nil
	must(t)(with.Current(ctx))
	if _, err := with.Capture(ctx, acc); !errors.Is(err, ErrUnavailable) {
		t.Errorf("capture: err = %v", err)
	}
}

// lateProvider refuses the account list until ready, like Toss before the IP is registered.
type lateProvider struct {
	marketdata.AccountReader
	ready bool
}

func (p *lateProvider) Accounts(ctx context.Context) ([]marketdata.AccountRef, error) {
	if !p.ready {
		return nil, marketdata.ErrForbidden
	}
	return p.AccountReader.Accounts(ctx)
}

func TestAccountsRegisterLate(t *testing.T) {
	p := &lateProvider{AccountReader: mock.New()}
	s := NewPortfolio(p, newStore(t))
	if _, err := s.Current(ctx); !errors.Is(err, ErrUpstreamForbidden) {
		t.Errorf("before: err = %v", err)
	}
	p.ready = true
	must(t)(s.Current(ctx))
}
