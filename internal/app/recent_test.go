package app

import (
	"testing"
	"time"

	"github.com/shopspring/decimal"

	"github.com/1ncarnati0n/PBai_backEnd/internal/domain"
)

func TestRecentIsKeptForAnHour(t *testing.T) {
	r := &scripted{bars: flat(20, 100)}
	r.bars[18].Close = decimal.NewFromInt(110)
	r.bars[19].Close = decimal.NewFromInt(999) // still trading
	c := NewCharts(r, newStore(t), "mock")
	now := time.Date(2026, 1, 20, 1, 0, 0, 0, time.UTC)
	c.now = func() time.Time { return now }
	for _, step := range []struct {
		after time.Duration
		reads int
	}{{0, 1}, {59 * time.Minute, 1}, {time.Minute, 2}} {
		now = now.Add(step.after)
		v, err := c.Recent(ctx, domain.MarketKR, "a")
		if err != nil || len(v.Closes) != 19 || v.To != "2026-01-19" || v.ReturnPct.String() != "10" || r.reads != step.reads {
			t.Errorf("after %s: %d reads, %+v, %v", step.after, r.reads, v, err)
		}
	}
}
