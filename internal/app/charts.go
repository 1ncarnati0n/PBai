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
	Interval         domain.Interval `json:"interval" enum:"day,week,month"`
	Bars             []ChartBar      `json:"bars" doc:"Oldest first. The first week or month may be partial, when the download began inside it"`
	SMA              []SMALine       `json:"sma"`
	Indicators       []IndicatorView `json:"indicators" doc:"The requested indicators, in the requested order"`
	FutureDates      []string        `json:"futureDates" doc:"Dates after the last bar for lines drawn ahead: weekdays, so holidays are not left out"`
}

// ChartOptions choose what is computed from a stored set. The zero value is
// daily bars without extra indicators.
type ChartOptions struct {
	Interval   domain.Interval
	Indicators []string // as indicator.Parse reads them
}

type IndicatorDefinition = indicator.Definition

type IndicatorView struct {
	Key    string          `json:"key" doc:"The indicator with every parameter written out, such as bb:20:2"`
	ID     string          `json:"id"`
	Params []float64       `json:"params"`
	Lines  []IndicatorLine `json:"lines"`
}

type IndicatorLine struct {
	ID     string             `json:"id"`
	Offset int                `json:"offset" doc:"Draw value i at bar i+offset"`
	Values []*decimal.Decimal `json:"values" doc:"One per bar; null when unknown: warm-up, undefined, or an unfinished bar"`
}

type ChartBar struct {
	Date    string          `json:"date" format:"date" doc:"Trading date in the market's own time zone; the first one of a week or month"`
	Through string          `json:"through" format:"date" doc:"Last trading date in the bar; the same as date for a daily bar"`
	Open    decimal.Decimal `json:"open"`
	High    decimal.Decimal `json:"high"`
	Low     decimal.Decimal `json:"low"`
	Close   decimal.Decimal `json:"close"`
	Volume  decimal.Decimal `json:"volume" doc:"0 on a halted day"`
	// Against the bar before, which a price from an after-market session can end.
	Change        *decimal.Decimal `json:"change" nullable:"true" doc:"close less the close of the bar before; null for the first bar"`
	ChangeRatePct *decimal.Decimal `json:"changeRatePct" nullable:"true" doc:"change over the close of the bar before, in percent"`
	Finished      bool             `json:"finished" doc:"False when the day, week or month was not over at asOf; indicators skip such a bar"`
}

type SMALine struct {
	Window int                `json:"window" doc:"Bars averaged"`
	Values []*decimal.Decimal `json:"values" doc:"One per bar; null during warm-up and on an unfinished bar"`
}

type Charts struct {
	reader   marketdata.BarReader
	store    BarStore
	source   string
	now      func() time.Time
	newID    func() string
	captures singleflight.Group
	recent   recentCloses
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
func (c *Charts) Capture(ctx context.Context, m domain.Market, code string, o ChartOptions) (ChartView, error) {
	requests, err := parseIndicators(o.Indicators) // before spending a download
	if err != nil {
		return ChartView{}, err
	}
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
		return c.view(r.Val.(domain.BarSet), o.Interval, requests)
	}
}

// Latest reads the newest stored set. It never calls the provider.
func (c *Charts) Latest(ctx context.Context, m domain.Market, code string, o ChartOptions) (ChartView, error) {
	requests, err := parseIndicators(o.Indicators)
	if err != nil {
		return ChartView{}, err
	}
	k := classify.KeyOf(m, code)
	set, err := c.store.LatestBarSet(ctx, k.Market, k.Code)
	if err != nil {
		return ChartView{}, err
	}
	return c.view(set, o.Interval, requests)
}

// BarSet reads one stored set.
func (c *Charts) BarSet(ctx context.Context, id string, o ChartOptions) (ChartView, error) {
	requests, err := parseIndicators(o.Indicators)
	if err != nil {
		return ChartView{}, err
	}
	set, err := c.store.BarSet(ctx, id)
	if err != nil {
		return ChartView{}, err
	}
	return c.view(set, o.Interval, requests)
}

// Indicators lists what a chart can be asked for.
func Indicators() []IndicatorDefinition { return indicator.Catalog() }

const (
	IndicatorVersion = indicator.Version
	MaxIndicators    = indicator.MaxRequests
)

func parseIndicators(texts []string) ([]indicator.Request, error) {
	if len(texts) > indicator.MaxRequests {
		return nil, fmt.Errorf("%w: 지표는 한 번에 %d개까지입니다", ErrInvalid, indicator.MaxRequests)
	}
	out := make([]indicator.Request, len(texts))
	for i, t := range texts {
		r, err := indicator.Parse(t)
		if err != nil {
			return nil, fmt.Errorf("%w: %w", ErrInvalid, err)
		}
		out[i] = r
	}
	return out, nil
}

func (c *Charts) view(s domain.BarSet, interval domain.Interval, requests []indicator.Request) (ChartView, error) {
	bars, unfinished, err := s.Periods(interval)
	if err != nil {
		return ChartView{}, fmt.Errorf("bar set %s: %w", s.ID, err)
	}
	finished := len(bars)
	if unfinished {
		finished--
	}
	v := ChartView{
		BarSetID: s.ID, Market: s.Market, Code: s.Code, Currency: s.Market.Currency(),
		Source: c.source, Provider: s.Provider, Adjusted: s.Adjusted, AsOf: s.CapturedAt,
		IndicatorVersion: indicator.Version, Interval: interval.OrDay(),
		Bars: make([]ChartBar, len(bars)), SMA: make([]SMALine, len(smaWindows)),
		Indicators: make([]IndicatorView, len(requests)), FutureDates: []string{},
	}
	closes := make([]decimal.Decimal, finished)
	series := indicator.Series{High: make([]float64, finished), Low: make([]float64, finished), Close: make([]float64, finished), Volume: make([]float64, finished)}
	for i, b := range bars {
		v.Bars[i] = ChartBar{Date: b.Date, Through: b.Through, Open: b.Open, High: b.High, Low: b.Low, Close: b.Close, Volume: b.Volume, Finished: i < finished}
		if i > 0 {
			prev := bars[i-1].Close
			change := b.Close.Sub(prev)
			rate := change.Mul(decimal.NewFromInt(100)).DivRound(prev, 4)
			v.Bars[i].Change, v.Bars[i].ChangeRatePct = &change, &rate
		}
		if i < finished {
			closes[i] = b.Close
			series.High[i], series.Low[i] = b.High.InexactFloat64(), b.Low.InexactFloat64()
			series.Close[i], series.Volume[i] = b.Close.InexactFloat64(), b.Volume.InexactFloat64()
		}
	}
	pad := func(values []*decimal.Decimal) []*decimal.Decimal {
		if unfinished {
			values = append(values, nil)
		}
		return values
	}
	for i, n := range smaWindows {
		v.SMA[i] = SMALine{Window: n, Values: pad(indicator.SMA(closes, n))}
	}
	ahead := 0
	for i, r := range requests {
		view := IndicatorView{Key: r.Key(), ID: r.Def.ID, Params: append([]float64{}, r.Params...), Lines: make([]IndicatorLine, len(r.Def.Lines))}
		for j, l := range r.Compute(series, interval.PerYear()) {
			view.Lines[j] = IndicatorLine{ID: r.Def.Lines[j].ID, Offset: l.Offset, Values: pad(l.Values)}
			ahead = max(ahead, l.Offset)
		}
		v.Indicators[i] = view
	}
	if ahead > 0 && len(bars) > 0 {
		if v.FutureDates, err = interval.After(bars[len(bars)-1].Through, ahead); err != nil {
			return ChartView{}, fmt.Errorf("bar set %s: %w", s.ID, err)
		}
	}
	return v, nil
}
