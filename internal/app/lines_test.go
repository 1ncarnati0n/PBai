package app

import (
	"errors"
	"testing"
	"time"

	"github.com/shopspring/decimal"

	"github.com/1ncarnati0n/PBai_backEnd/internal/domain"
)

func TestLinesFollowASplit(t *testing.T) {
	r, store := &scripted{bars: flat(20, 100)}, newStore(t)
	c, l := NewCharts(r, store, "mock"), NewLines(store)
	now := time.Date(2026, 1, 20, 1, 0, 0, 0, time.UTC) // the 20th is still trading in Seoul
	c.now = func() time.Time { return now }
	at := func(date string, price int64) domain.LinePoint {
		return domain.LinePoint{Date: date, Price: decimal.NewFromInt(price)}
	}
	first := mustChart(t)(c.Capture(ctx, domain.MarketKR, "a", ChartOptions{}))
	save := func(id, set string, kind domain.LineKind, p ...domain.LinePoint) error {
		return l.Save(ctx, domain.MarketKR, "a", id, set, kind, p)
	}
	for _, err := range []error{
		save("", first.BarSetID, domain.LineHorizontal, at("2026-01-05", 90)),
		save("", first.BarSetID, domain.LineTrend, at("2026-01-05", 80), at("2026-01-09", 120)),
	} {
		if err != nil {
			t.Fatal(err)
		}
	}
	list := func() []domain.ChartLine {
		t.Helper()
		out, err := l.List(ctx, domain.MarketKR, "A")
		if err != nil || len(out) != 2 {
			t.Fatal(out, err)
		}
		return out
	}
	if got := list(); got[0].Points[0].Price.String() != "90" || got[0].RefDate != "2026-01-19" {
		t.Errorf("as drawn: %+v", got[0])
	}

	// Two for one: the whole adjusted past halves, and the lines with it.
	r.bars, now = flat(21, 50), now.Add(48*time.Hour)
	second := mustChart(t)(c.Capture(ctx, domain.MarketKR, "A", ChartOptions{}))
	got := list()
	if got[0].Points[0].Price.String() != "45" || got[1].Points[0].Price.String() != "40" || got[1].Points[1].Price.String() != "60" {
		t.Errorf("after the split: %+v", got)
	}
	// Moved on the new bars: from now on in their prices.
	if err := save(got[0].ID, second.BarSetID, domain.LineHorizontal, at("2026-01-05", 44)); err != nil {
		t.Fatal(err)
	}
	if got := list(); got[0].Points[0].Price.String() != "44" {
		t.Errorf("moved: %+v", got[0])
	}

	set := second.BarSetID
	for name, err := range map[string]error{
		"one point":   save("", set, domain.LineTrend, at("2026-01-05", 1)),
		"same day":    save("", set, domain.LineTrend, at("2026-01-05", 1), at("2026-01-05", 2)),
		"zero":        save("", set, domain.LineHorizontal, at("2026-01-05", 0)),
		"future":      save("", set, domain.LineHorizontal, at("2026-02-05", 1)),
		"no such set": save("", "x", domain.LineHorizontal, at("2026-01-05", 1)),
		"kind":        save("", set, "circle", at("2026-01-05", 1)),
	} {
		if !errors.Is(err, ErrInvalid) {
			t.Errorf("%s: %v", name, err)
		}
	}
	if err := save("gone", set, domain.LineHorizontal, at("2026-01-05", 1)); !errors.Is(err, ErrNotFound) {
		t.Errorf("moving an absent line: %v", err)
	}
	if err := l.Delete(ctx, domain.MarketUS, "A", got[0].ID); !errors.Is(err, ErrNotFound) {
		t.Errorf("deleting under another security: %v", err)
	}
	if err := l.Delete(ctx, domain.MarketKR, "a", got[0].ID); err != nil {
		t.Error(err)
	}
}
