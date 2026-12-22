package app

import (
	"context"
	"fmt"
	"time"

	"github.com/google/uuid"
	"github.com/shopspring/decimal"
	"golang.org/x/sync/singleflight"

	"github.com/1ncarnati0n/PBai_backEnd/internal/classify"
	"github.com/1ncarnati0n/PBai_backEnd/internal/domain"
	"github.com/1ncarnati0n/PBai_backEnd/internal/indicator"
	"github.com/1ncarnati0n/PBai_backEnd/internal/marketdata"
)

// smaWindows are about one, three and six months of trading days.
var smaWindows = []int{20, 60, 120}

// BarStore keeps bar sets. Missing records are ErrNotFound.
type BarStore interface {
	AddBarSet(ctx context.Context, s domain.BarSet) error
	BarSet(ctx context.Context, id string) (domain.BarSet, error)
	LatestBarSet(ctx context.Context, m domain.Market, code string) (domain.BarSet, error)
}

// ChartView is one stored bar set with its indicators.
type ChartView struct {
	BarSetID         string          `json:"barSetId"`
	Market           domain.Market   `json:"market" enum:"KR,US"`
	Code             string          `json:"code"`
	Currency         domain.Currency `json:"currency" enum:"KRW,USD"`
	Source           string          `json:"source" enum:"mock,live"`
	Provider         string          `json:"provider" doc:"Who supplied and adjusted the prices: mock, toss or kis"`
	Adjusted         bool            `json:"adjusted" doc:"Prices are adjusted for splits and the like; small cash dividends are not"`
	AsOf             time.Time       `json:"asOf" doc:"When the bars were downloaded"`
	IndicatorVersion string          `json:"indicatorVersion"`
	Bars             []ChartBar      `json:"bars" doc:"Oldest first"`
	SMA              []SMALine       `json:"sma"`
}

type ChartBar struct {
	Date     string          `json:"date" format:"date" doc:"Trading date in the market's own time zone"`
	Open     decimal.Decimal `json:"open"`
	High     decimal.Decimal `json:"high"`
	Low      decimal.Decimal `json:"low"`
	Close    decimal.Decimal `json:"close"`
	Volume   decimal.Decimal `json:"volume" doc:"0 on a halted day"`
	Finished bool            `json:"finished" doc:"False when the trading day was not over at asOf; indicators skip such a bar"`
}

type SMALine struct {
	Window int                `json:"window" doc:"Trading days averaged"`
	Values []*decimal.Decimal `json:"values" doc:"One per bar; null during warm-up and on an unfinished bar"`
}

type Charts struct {
	reader   marketdata.BarReader
	store    BarStore
	source   string
	now      func() time.Time
	newID    func() string
	captures singleflight.Group
}

// NewCharts accepts a nil reader: stored sets stay readable and captures return ErrUnavailable.
func NewCharts(r marketdata.BarReader, s BarStore, source string) *Charts {
	return &Charts{
		reader: r, store: s, source: source,
		now:   time.Now,
		newID: func() string { return uuid.Must(uuid.NewV7()).String() },
	}
}

// Capture downloads the daily bars and stores them as a new set. Overlapping
// calls for one security share a download.
func (c *Charts) Capture(ctx context.Context, m domain.Market, code string) (ChartView, error) {
	if c.reader == nil {
		return ChartView{}, ErrUnavailable
	}
	k := classify.KeyOf(m, code)
	shared := context.WithoutCancel(ctx)
	done := c.captures.DoChan(string(k.Market)+"/"+k.Code, func() (any, error) {
		ctx, cancel := context.WithTimeout(shared, captureTimeout)
		defer cancel()
		// Stamped first: a bar read just before the close must not pass as finished.
		at := c.now().UTC()
		set, err := c.reader.DailyBars(ctx, k.Market, k.Code)
		if err != nil {
			return nil, err
		}
		set.ID, set.Market, set.Code, set.CapturedAt = c.newID(), k.Market, k.Code, at
		return set, c.store.AddBarSet(ctx, set)
	})
	select {
	case <-ctx.Done():
		return ChartView{}, ctx.Err()
	case r := <-done:
		if r.Err != nil {
			return ChartView{}, r.Err
		}
		return c.view(r.Val.(domain.BarSet))
	}
}

// Latest reads the newest stored set. It never calls the provider.
func (c *Charts) Latest(ctx context.Context, m domain.Market, code string) (ChartView, error) {
	k := classify.KeyOf(m, code)
	set, err := c.store.LatestBarSet(ctx, k.Market, k.Code)
	if err != nil {
		return ChartView{}, err
	}
	return c.view(set)
}

// BarSet reads one stored set.
func (c *Charts) BarSet(ctx context.Context, id string) (ChartView, error) {
	set, err := c.store.BarSet(ctx, id)
	if err != nil {
		return ChartView{}, err
	}
	return c.view(set)
}

func (c *Charts) view(s domain.BarSet) (ChartView, error) {
	unfinished, err := s.LastUnfinished()
	if err != nil {
		return ChartView{}, fmt.Errorf("bar set %s: %w", s.ID, err)
	}
	finished := len(s.Bars)
	if unfinished {
		finished--
	}
	v := ChartView{
		BarSetID: s.ID, Market: s.Market, Code: s.Code, Currency: s.Market.Currency(),
		Source: c.source, Provider: s.Provider, Adjusted: s.Adjusted, AsOf: s.CapturedAt,
		IndicatorVersion: indicator.Version, Bars: make([]ChartBar, len(s.Bars)), SMA: make([]SMALine, len(smaWindows)),
	}
	closes := make([]decimal.Decimal, finished)
	for i, b := range s.Bars {
		v.Bars[i] = ChartBar{Date: b.Date, Open: b.Open, High: b.High, Low: b.Low, Close: b.Close, Volume: b.Volume, Finished: i < finished}
		if i < finished {
			closes[i] = b.Close
		}
	}
	for i, n := range smaWindows {
		values := indicator.SMA(closes, n)
		if unfinished {
			values = append(values, nil)
		}
		v.SMA[i] = SMALine{Window: n, Values: values}
	}
	return v, nil
}
