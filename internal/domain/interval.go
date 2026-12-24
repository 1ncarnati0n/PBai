package domain

import (
	"fmt"
	"time"
)

// Interval is the length of a chart bar. The zero value is a day.
type Interval string

const (
	Day   Interval = "day"
	Week  Interval = "week"
	Month Interval = "month"
)

func (i Interval) OrDay() Interval {
	if i == "" {
		return Day
	}
	return i
}

// PerYear is how many bars count as a year when a volatility is annualised.
func (i Interval) PerYear() int {
	switch i {
	case Week:
		return 52
	case Month:
		return 12
	}
	return 252
}

// start is the first calendar day of the bar holding day: itself, its Monday, or the first of its month.
func (i Interval) start(day time.Time) time.Time {
	switch i {
	case Week:
		return day.AddDate(0, 0, -(int(day.Weekday())+6)%7)
	case Month:
		return day.AddDate(0, 0, 1-day.Day())
	}
	return day
}

func (i Interval) next(start time.Time) time.Time {
	switch i {
	case Week:
		return start.AddDate(0, 0, 7)
	case Month:
		return start.AddDate(0, 1, 0)
	}
	return start.AddDate(0, 0, 1)
}

func weekend(t time.Time) bool { return t.Weekday() == time.Saturday || t.Weekday() == time.Sunday }

// After lists the first weekdays of the n bars that follow the one holding
// date. Holidays are not known here, so some may turn out not to be trading days.
func (i Interval) After(date string, n int) ([]string, error) {
	day, err := time.Parse(time.DateOnly, date)
	if err != nil {
		return nil, err
	}
	out := make([]string, 0, n)
	for start := i.next(i.start(day)); len(out) < n; start = i.next(start) {
		first := start
		for weekend(first) {
			first = first.AddDate(0, 0, 1)
		}
		if i.OrDay() == Day && first != start {
			continue
		}
		out = append(out, first.Format(time.DateOnly))
	}
	return out, nil
}

// PeriodBar is a bar over one or more trading days: Date is the first, Through the last.
type PeriodBar struct {
	Bar
	Through string
}

// Periods joins the daily bars into bars of the interval and reports whether
// the last one could still change when the set was captured. A week or month
// ends with its last weekday, so before a holiday it only counts as unfinished for longer.
func (s BarSet) Periods(i Interval) ([]PeriodBar, bool, error) {
	if i = i.OrDay(); i != Day && i != Week && i != Month {
		return nil, false, fmt.Errorf("unknown interval %q", i)
	}
	unfinished, err := s.LastUnfinished()
	if err != nil {
		return nil, false, err
	}
	out := make([]PeriodBar, 0, len(s.Bars))
	var period time.Time
	for _, b := range s.Bars {
		day, err := time.Parse(time.DateOnly, b.Date)
		if err != nil {
			return nil, false, err
		}
		if start := i.start(day); len(out) == 0 || !start.Equal(period) {
			period = start
			out = append(out, PeriodBar{Bar: b, Through: b.Date})
			continue
		}
		p := &out[len(out)-1]
		if b.High.GreaterThan(p.High) {
			p.High = b.High
		}
		if b.Low.LessThan(p.Low) {
			p.Low = b.Low
		}
		p.Close, p.Volume, p.Through = b.Close, p.Volume.Add(b.Volume), b.Date
	}
	if i == Day || len(out) == 0 {
		return out, unfinished, nil
	}
	end := i.next(period).AddDate(0, 0, -1)
	for weekend(end) {
		end = end.AddDate(0, 0, -1)
	}
	// The same rule as for a day, asked about the period's last weekday.
	open, err := BarSet{Market: s.Market, CapturedAt: s.CapturedAt, Bars: []Bar{{Date: end.Format(time.DateOnly)}}}.LastUnfinished()
	return out, unfinished || open, err
}
