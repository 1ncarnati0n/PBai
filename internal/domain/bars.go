package domain

import (
	"fmt"
	"time"
	_ "time/tzdata" // zones must load on any host

	"github.com/shopspring/decimal"
)

// Zone is where the market's trading dates are counted.
func (m Market) Zone() (*time.Location, error) {
	switch m {
	case MarketKR:
		return time.LoadLocation("Asia/Seoul")
	case MarketUS:
		return time.LoadLocation("America/New_York")
	}
	return nil, fmt.Errorf("unknown market %q", m)
}

func (m Market) Currency() Currency {
	if m == MarketUS {
		return USD
	}
	return KRW
}

// Bar is one trading day. Date is the market's local trading date, never a timestamp.
type Bar struct {
	Date                   string // 2006-01-02
	Open, High, Low, Close decimal.Decimal
	Volume                 decimal.Decimal
}

// BarSet is one download of a security's daily bars, oldest first. It is
// immutable: a split changes every earlier adjusted price, so bars of two
// downloads are never joined into one series.
type BarSet struct {
	ID         string
	Market     Market
	Code       string
	Provider   string // mock, toss or kis; they adjust prices differently
	Adjusted   bool
	CapturedAt time.Time // when the download started
	Bars       []Bar
}

// closeHour is when the last session of a trading date ends, local time: the
// Korean after-market and Toss's US trading day both end at 20:00. On days
// that end earlier a finished bar only counts as unfinished for longer.
const closeHour = 20

// LastUnfinished reports whether the newest bar could still change when the set was captured.
func (s BarSet) LastUnfinished() (bool, error) {
	if len(s.Bars) == 0 {
		return false, nil
	}
	zone, err := s.Market.Zone()
	if err != nil {
		return false, err
	}
	day, err := time.ParseInLocation(time.DateOnly, s.Bars[len(s.Bars)-1].Date, zone)
	if err != nil {
		return false, err
	}
	end := time.Date(day.Year(), day.Month(), day.Day(), closeHour, 0, 0, 0, zone)
	return s.CapturedAt.Before(end), nil
}
