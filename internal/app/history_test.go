package app

import (
	"errors"
	"testing"
	"time"

	"github.com/shopspring/decimal"

	"github.com/1ncarnati0n/PBai_backEnd/internal/domain"
	"github.com/1ncarnati0n/PBai_backEnd/internal/marketdata/mock"
)

func TestHistoryHasOnePointPerKoreanDay(t *testing.T) {
	p := mock.New()
	s, provider, acc := newService(t, p)
	if v := mustHistory(t, s, acc); len(v.Points) != 0 || len(v.Underlyings) != 0 {
		t.Errorf("no snapshot yet: %+v", v)
	}
	capture := func(at string, fx int64, cashFails bool) string {
		t.Helper()
		when, err := time.Parse(time.RFC3339, at)
		if err != nil {
			t.Fatal(err)
		}
		s.now = func() time.Time { return when }
		p.Fx = decimal.NewFromInt(fx)
		p.CashFails = map[domain.Currency]bool{domain.USD: cashFails}
		return must(t)(s.Capture(ctx, acc)).SnapshotID
	}
	capture("2026-12-20T09:00:00+09:00", 1300, false)
	d20 := capture("2026-12-20T23:30:00+09:00", 1350, false)
	capture("2026-12-21T10:00:00+09:00", 1360, true) // the only one of its day
	d22 := capture("2026-12-22T00:10:00+09:00", 1390, false)
	capture("2026-12-22T09:00:00+09:00", 1400, true) // later, but incomplete
	reads := provider.reads

	v := mustHistory(t, s, acc)
	if len(v.Points) != 2 || v.Points[0].SnapshotID != d20 || v.Points[1].SnapshotID != d22 || v.Points[1].Date != "2026-12-22" || v.Truncated {
		t.Fatalf("points = %+v", v.Points)
	}
	if len(v.IncompleteDays) != 1 || v.IncompleteDays[0] != "2026-12-21" {
		t.Errorf("incomplete days = %v", v.IncompleteDays)
	}
	// 12,684 dollars of holdings + 2,200 of cash at each day's rate, on 18,045,500 won.
	if a, b := v.Points[0], v.Points[1]; a.TotalKRW.String() != "38138900" || b.TotalKRW.String() != "38734260" || b.FxUSDKRW.String() != "1390" {
		t.Errorf("totals = %s, %s", a.TotalKRW, b.TotalKRW)
	}
	// The S&P 500 funds of both tracks are one line, and it is the largest.
	if v.Underlyings[0].ID != "sp500" || len(v.Points[1].Exposures) != len(v.Underlyings) || v.Points[1].Exposures[0].GrossPct == nil {
		t.Errorf("underlyings = %+v, exposures = %+v", v.Underlyings, v.Points[1].Exposures)
	}
	if _, err := s.History(ctx, "nope"); !errors.Is(err, ErrNotFound) {
		t.Errorf("unknown account: %v", err)
	}
	if provider.reads != reads {
		t.Errorf("history read the provider")
	}
}

func mustHistory(t *testing.T, s *Portfolio, acc string) HistoryView {
	t.Helper()
	v, err := s.History(ctx, acc)
	if err != nil {
		t.Fatal(err)
	}
	return v
}
