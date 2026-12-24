package domain

import (
	"slices"
	"testing"
	"time"

	"github.com/shopspring/decimal"
)

func TestPeriods(t *testing.T) {
	bar := func(date string, o, h, l, c, v int64) Bar {
		d := decimal.NewFromInt
		return Bar{Date: date, Open: d(o), High: d(h), Low: d(l), Close: d(c), Volume: d(v)}
	}
	set := BarSet{Market: MarketKR, Bars: []Bar{
		bar("2026-12-24", 10, 12, 9, 11, 5), // Thursday; Friday is Christmas
		bar("2026-12-28", 11, 15, 11, 14, 1), bar("2026-12-30", 14, 14, 8, 9, 2),
		bar("2027-01-04", 9, 10, 9, 10, 3),
	}}
	for _, c := range []struct {
		interval   Interval
		at         string
		want       []string
		unfinished bool
	}{
		{Week, "2027-01-08T19:59:00+09:00", []string{"2026-12-24", "2026-12-28", "2027-01-04"}, true},
		{Week, "2027-01-08T20:00:00+09:00", []string{"2026-12-24", "2026-12-28", "2027-01-04"}, false},
		{Month, "2027-01-08T20:00:00+09:00", []string{"2026-12-24", "2027-01-04"}, true},
		{"", "2027-01-08T20:00:00+09:00", []string{"2026-12-24", "2026-12-28", "2026-12-30", "2027-01-04"}, false},
	} {
		set.CapturedAt, _ = time.Parse(time.RFC3339, c.at)
		got, unfinished, err := set.Periods(c.interval)
		var dates []string
		for _, b := range got {
			dates = append(dates, b.Date)
		}
		if err != nil || unfinished != c.unfinished || !slices.Equal(dates, c.want) {
			t.Errorf("%q at %s: %v, %v, %v", c.interval, c.at, dates, unfinished, err)
		}
		if c.interval == Week {
			w := got[1]
			if w.Through != "2026-12-30" || w.Open.String() != "11" || w.High.String() != "15" || w.Low.String() != "8" || w.Close.String() != "9" || w.Volume.String() != "3" {
				t.Errorf("joined week = %+v", w)
			}
		}
	}
	if _, _, err := set.Periods("hour"); err == nil {
		t.Error("an unknown interval passed")
	}
}

func TestAfter(t *testing.T) {
	for _, c := range []struct {
		interval Interval
		want     []string
	}{
		{Day, []string{"2026-12-31", "2027-01-01", "2027-01-04"}},
		{Week, []string{"2027-01-04", "2027-01-11", "2027-01-18"}},
		{Month, []string{"2027-01-01", "2027-02-01", "2027-03-01"}},
	} {
		if got, err := c.interval.After("2026-12-30", 3); err != nil || !slices.Equal(got, c.want) {
			t.Errorf("%s: %v, %v", c.interval, got, err)
		}
	}
}
