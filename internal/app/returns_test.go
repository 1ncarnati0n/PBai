package app

import (
	"strings"
	"testing"
	"time"

	"github.com/shopspring/decimal"

	"github.com/1ncarnati0n/PBai_backEnd/internal/domain"
	"github.com/1ncarnati0n/PBai_backEnd/internal/marketdata/mock"
	"github.com/1ncarnati0n/PBai_backEnd/internal/storage/sqlite"
)

// returnsAt has one snapshot of the mock account taken at noon on 2026-12-24 in Korea.
func returnsAt(t *testing.T, m *mock.Provider, change func([]domain.Transaction) []domain.Transaction) (*Returns, *Charts, string) {
	t.Helper()
	now := func() time.Time { return time.Date(2026, 12, 24, 3, 0, 0, 0, time.UTC) }
	m.Now = now
	port, _, id := newService(t, m)
	port.now = now
	must(t)(port.Capture(ctx, id))
	store := port.store.(*sqlite.Store)
	l := NewLedger(&recorded{Provider: m, change: change}, port, NewSecurities(m, m, store))
	l.now = now
	charts := NewCharts(m, store, "mock")
	charts.now = now
	return NewReturns(l, store), charts, id
}

func TestReturnsSince(t *testing.T) {
	s, charts, id := returnsAt(t, mock.New(), nil)
	v, err := s.Since(ctx, id, "069500")
	if err != nil || v.Decision.State != Allowed || v.Since != "2025-03-04" || v.Days != 660 || v.GainKRW.String() != "4209440" {
		t.Fatalf("%+v, %v", v, err)
	}
	// Solved apart from this code: 20,000,000 for 660 days, 15,000,000 for 324, less 326,340 for 142.
	if v.Return.PeriodPct.String() != "15.58" {
		t.Errorf("period = %s", v.Return.PeriodPct)
	}
	if v.Benchmark.State != "needs_bars" {
		t.Errorf("before the bars: %+v", v.Benchmark)
	}
	if _, err := charts.Capture(ctx, domain.MarketKR, "069500", ChartOptions{}); err != nil {
		t.Fatal(err)
	}
	v, err = s.Since(ctx, id, "069500")
	b := v.Benchmark
	if err != nil || b.State != "compared" || b.Return == nil || !b.ValueKRW.Add(*b.AheadKRW).Equal(*v.TotalKRW) || b.Through != "2026-12-24" {
		t.Errorf("compared: %+v, %v", b, err)
	}
	// Bars from the day before do not match today's total.
	charts.now = func() time.Time { return time.Date(2026, 12, 23, 3, 0, 0, 0, time.UTC) }
	if _, err := charts.Capture(ctx, domain.MarketKR, "360750", ChartOptions{}); err != nil {
		t.Fatal(err)
	}
	if v, err = s.Since(ctx, id, "360750"); err != nil || v.Benchmark.State != "needs_bars" || !strings.Contains(v.Benchmark.Reason, "오래됐") {
		t.Errorf("old bars: %+v, %v", v.Benchmark, err)
	}
	charts.now = s.ledger.now
	// Listed after the first deposit.
	if _, err := charts.Capture(ctx, domain.MarketKR, mock.ShortCode, ChartOptions{}); err != nil {
		t.Fatal(err)
	}
	if v, err = s.Since(ctx, id, mock.ShortCode); err != nil || v.Benchmark.State != "withheld" || !strings.Contains(v.Benchmark.Reason, "첫 입금일") {
		t.Errorf("short: %+v, %v", v.Benchmark, err)
	}
	if v, err = s.Since(ctx, id, ""); err != nil || v.Benchmark != nil {
		t.Errorf("none asked for: %+v, %v", v.Benchmark, err)
	}
}

func TestReturnsAreWithheld(t *testing.T) {
	for want, c := range map[string]struct {
		breaks func(*mock.Provider)
		change func([]domain.Transaction) []domain.Transaction
	}{
		"USD": {func(p *mock.Provider) { p.CashFails = map[domain.Currency]bool{domain.USD: true} }, nil},
		"들어오거나 나간 주식": {nil, func(rows []domain.Transaction) []domain.Transaction {
			x := rows[len(rows)-1]
			x.Type, x.Net = domain.TxSecurityIn, nil
			return append(rows, x)
		}},
		"입금 내역이 없습니다": {nil, func([]domain.Transaction) []domain.Transaction { return nil }},
	} {
		m := mock.New()
		if c.breaks != nil {
			c.breaks(m)
		}
		s, _, id := returnsAt(t, m, c.change)
		v, err := s.Since(ctx, id, "069500")
		if err != nil || v.Decision.State != Withheld || !strings.Contains(v.Decision.Reason, want) || v.Return != nil || v.Benchmark != nil || v.GainKRW != nil {
			t.Errorf("%s: %+v, %v", want, v, err)
		}
	}
}

func TestRestOfAChange(t *testing.T) {
	m := mock.New()
	noon := time.Date(2026, 12, 24, 3, 0, 0, 0, time.UTC)
	s, _, id := returnsAt(t, m, func(rows []domain.Transaction) []domain.Transaction {
		x, at := rows[len(rows)-1], noon.Add(time.Hour)
		x.Net, x.At, x.Date = won(1_000_000), &at, "2026-12-24"
		return append(rows, x)
	})
	port := s.ledger.portfolio
	first, err := port.Latest(ctx, id)
	if err != nil {
		t.Fatal(err)
	}
	if v, err := s.Rest(ctx, first.SnapshotID, ""); err != nil || v.Decision.State != Withheld {
		t.Errorf("one snapshot: %+v, %v", v, err)
	}
	m.CashAmount = map[domain.Currency]decimal.Decimal{domain.KRW: *won(4_500_000)}
	port.now = func() time.Time { return noon.Add(2 * time.Hour) }
	second := must(t)(port.Capture(ctx, id))
	v, err := s.Rest(ctx, second.SnapshotID, first.SnapshotID)
	if err != nil || v.Decision.State != Allowed || !v.Split.NetPaidInKRW.Equal(*won(1_000_000)) || !v.Split.RestKRW.IsZero() {
		t.Errorf("a deposit between: %+v, %v", v, err)
	}
}
