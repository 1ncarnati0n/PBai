package app

import (
	"errors"
	"strings"
	"testing"
	"time"

	"github.com/shopspring/decimal"

	"github.com/1ncarnati0n/PBai_backEnd/internal/domain"
	"github.com/1ncarnati0n/PBai_backEnd/internal/marketdata/mock"
)

func TestChangePicksItsBaseline(t *testing.T) {
	p := mock.New()
	s, provider, acc := newService(t, p)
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
	change := func(id, from string) ChangeView {
		t.Helper()
		v, err := s.Change(ctx, id, from)
		if err != nil {
			t.Fatal(err)
		}
		return v
	}
	first := capture("2026-12-20T09:00:00+09:00", 1300, false)
	if v := change(first, ""); v.State != "no_baseline" || v.Change != nil || len(v.Baselines) != 0 {
		t.Errorf("first snapshot: %+v", v)
	}
	second := capture("2026-12-20T23:30:00+09:00", 1350, false)
	if v := change(second, ""); v.State != "compared" || v.From.SnapshotID != first {
		t.Errorf("only the same day: %+v", v)
	}
	broken := capture("2026-12-21T10:00:00+09:00", 1360, true)
	today1 := capture("2026-12-22T00:10:00+09:00", 1390, false) // still the 21st in UTC
	today2 := capture("2026-12-22T09:00:00+09:00", 1400, false)

	v := change(today2, "")
	if v.State != "compared" || v.From.SnapshotID != second || v.Skipped != 1 {
		t.Fatalf("yesterday is incomplete, so the day before: %+v", v)
	}
	if len(v.Baselines) != 2 || v.Baselines[0].SnapshotID != today1 || v.Baselines[1].SnapshotID != second {
		t.Errorf("baselines = %+v", v.Baselines)
	}
	// Only the rate moved: 50 won on 12,684 + 2,200 dollars.
	if c := v.Change; c.FxKRW.String() != "744200" || !c.PriceKRW.IsZero() || !c.OtherKRW.IsZero() {
		t.Errorf("change = %+v", c)
	}
	if v := change(today2, today1); v.From.SnapshotID != today1 || v.Change.FxKRW.String() != "148840" {
		t.Errorf("chosen baseline: %+v", v)
	}
	if v := change(today2, broken); v.State != "withheld" || v.Change != nil || !strings.HasPrefix(v.Reason, "비교할 기록: ") {
		t.Errorf("incomplete baseline: %+v", v)
	}
	if v := change(broken, ""); v.State != "withheld" || v.Change != nil || !strings.HasPrefix(v.Reason, "지금 기록: ") {
		t.Errorf("incomplete snapshot: %+v", v)
	}
	for _, bad := range []string{today2, "nope"} {
		if _, err := s.Change(ctx, today1, bad); !errors.Is(err, ErrInvalid) {
			t.Errorf("from %s: %v", bad, err)
		}
	}
	if _, err := s.Change(ctx, "nope", ""); !errors.Is(err, ErrNotFound) {
		t.Errorf("unknown snapshot: %v", err)
	}
	if provider.reads != 5 {
		t.Errorf("comparing read the provider: %d", provider.reads)
	}
}
