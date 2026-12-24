package toss

import (
	"context"
	"fmt"
	"net/url"
	"slices"
	"strconv"
	"time"

	"github.com/shopspring/decimal"

	"github.com/1ncarnati0n/PBai_backEnd/internal/domain"
	"github.com/1ncarnati0n/PBai_backEnd/internal/marketdata"
)

// Five pages of 200 are about four years. Every refresh stores the whole
// window again, so a longer one costs storage as well as calls.
const (
	pageSize = "200"
	maxPages = 5
)

type candle struct {
	Time     time.Time        `json:"timestamp"`
	Open     *decimal.Decimal `json:"openPrice"`
	High     *decimal.Decimal `json:"highPrice"`
	Low      *decimal.Decimal `json:"lowPrice"`
	Close    *decimal.Decimal `json:"closePrice"`
	Volume   *decimal.Decimal `json:"volume"`
	Currency domain.Currency  `json:"currency"`
}

func (p *Provider) DailyBars(ctx context.Context, m domain.Market, code string) (domain.BarSet, error) {
	return p.bars(ctx, m, code, pageSize, maxPages)
}

func (p *Provider) RecentBars(ctx context.Context, m domain.Market, code string) (domain.BarSet, error) {
	return p.bars(ctx, m, code, strconv.Itoa(marketdata.RecentCount), 1)
}

func (p *Provider) bars(ctx context.Context, m domain.Market, code, count string, pages int) (domain.BarSet, error) {
	zone, err := m.Zone()
	if err != nil {
		return domain.BarSet{}, err
	}
	q := url.Values{"symbol": {code}, "interval": {"1d"}, "count": {count}, "adjusted": {"true"}}
	var bars []domain.Bar // newest first, as Toss sends them
	for range pages {
		var page struct {
			Candles []candle `json:"candles"`
			Next    *string  `json:"nextBefore"`
		}
		if err := p.get(ctx, "/api/v1/candles?"+q.Encode(), "", &page); err != nil {
			return domain.BarSet{}, err
		}
		for _, c := range page.Candles {
			b, err := c.toDomain(m, zone)
			if err != nil {
				return domain.BarSet{}, err
			}
			bars = append(bars, b)
		}
		if page.Next == nil || len(page.Candles) == 0 {
			break
		}
		q.Set("before", *page.Next)
	}
	slices.Reverse(bars)
	// CheckBars also catches pages that overlap or do not move back.
	return domain.BarSet{Provider: "toss", Adjusted: true, Bars: bars}, marketdata.CheckBars(bars)
}

func (c candle) toDomain(m domain.Market, zone *time.Location) (domain.Bar, error) {
	// Toss takes a symbol without a market, so the currency tells whose it is.
	if c.Currency != m.Currency() {
		return domain.Bar{}, fmt.Errorf("%w: %s candles in %q", marketdata.ErrUnknownSymbol, m, c.Currency)
	}
	for _, v := range []*decimal.Decimal{c.Open, c.High, c.Low, c.Close, c.Volume} {
		if v == nil {
			return domain.Bar{}, fmt.Errorf("%w: candle without a price or volume", marketdata.ErrUpstream)
		}
	}
	// Written in Korean time, but it is midnight in the market's own zone.
	local := c.Time.In(zone)
	if h, min, s := local.Clock(); h+min+s != 0 {
		return domain.Bar{}, fmt.Errorf("%w: daily candle at %s", marketdata.ErrUpstream, c.Time)
	}
	return domain.Bar{Date: local.Format(time.DateOnly), Open: *c.Open, High: *c.High, Low: *c.Low, Close: *c.Close, Volume: *c.Volume}, nil
}
