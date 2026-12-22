package domain

import (
	"testing"
	"time"
)

func TestLastUnfinished(t *testing.T) {
	for _, c := range []struct {
		market     Market
		date, at   string
		unfinished bool
	}{
		{MarketKR, "2026-12-22", "2026-12-22T19:59:59+09:00", true},
		{MarketKR, "2026-12-22", "2026-12-22T20:00:00+09:00", false},
		// 20:00 in New York is 10:00 the next day in Seoul in winter, 09:00 in summer.
		{MarketUS, "2026-12-22", "2026-12-23T09:59:59+09:00", true},
		{MarketUS, "2026-12-22", "2026-12-23T10:00:00+09:00", false},
		{MarketUS, "2026-07-01", "2026-07-02T08:59:59+09:00", true},
		{MarketUS, "2026-07-01", "2026-07-02T09:00:00+09:00", false},
	} {
		at, _ := time.Parse(time.RFC3339, c.at)
		got, err := BarSet{Market: c.market, CapturedAt: at, Bars: []Bar{{Date: c.date}}}.LastUnfinished()
		if err != nil || got != c.unfinished {
			t.Errorf("%s %s at %s: %v, %v", c.market, c.date, c.at, got, err)
		}
	}
}
