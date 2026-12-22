package toss

import (
	"context"
	"fmt"
	"log/slog"
	"net/url"
	"slices"
	"strings"
	"sync"
	"time"

	"github.com/shopspring/decimal"

	"github.com/1ncarnati0n/PBai_backEnd/internal/domain"
	"github.com/1ncarnati0n/PBai_backEnd/internal/marketdata"
)

const (
	pricesPerCall = 200
	// closeGap spaces the close lookups under Toss's 20 candle calls a second.
	closeGap = 60 * time.Millisecond
	// auctionDelay: the KRX closing auction prints in the minute after the
	// regular session ends; the next session's trades begin ten minutes after.
	auctionDelay = 10 * time.Minute
	keepCloses   = 14 * 24 * time.Hour
)

// closeKey is a security on the trading day its price belongs to.
type closeKey struct {
	market domain.Market
	code   string
	day    string
}

// closes remembers previous closes, which do not change during a trading day.
type closes struct {
	mu    sync.Mutex
	known map[closeKey]*decimal.Decimal // nil: there is none
	ends  map[string]time.Time          // KR trading day → end of the regular session before it
}

func (p *Provider) Quotes(ctx context.Context, m domain.Market, codes []string) ([]domain.Quote, error) {
	zone, err := m.Zone()
	if err != nil {
		return nil, err
	}
	var out []domain.Quote
	for chunk := range slices.Chunk(codes, pricesPerCall) {
		var rows []struct {
			Symbol   string           `json:"symbol"`
			At       *time.Time       `json:"timestamp"`
			Last     *decimal.Decimal `json:"lastPrice"`
			Currency domain.Currency  `json:"currency"`
		}
		if err := p.get(ctx, "/api/v1/prices?"+url.Values{"symbols": {strings.Join(chunk, ",")}}.Encode(), "", &rows); err != nil {
			return nil, err
		}
		for _, r := range rows {
			if r.Currency != m.Currency() {
				continue // the same code in the other market
			}
			if r.Last == nil || !r.Last.IsPositive() {
				return nil, fmt.Errorf("%w: %s without a price", marketdata.ErrUpstream, r.Symbol)
			}
			out = append(out, domain.Quote{Market: m, Code: r.Symbol, Last: *r.Last, TradedAt: r.At})
		}
	}
	return out, p.addCloses(ctx, zone, out)
}

// addCloses fills PrevClose. A price without its close is still worth showing,
// so a failed lookup is logged and tried again on the next call.
func (p *Provider) addCloses(ctx context.Context, zone *time.Location, quotes []domain.Quote) error {
	var wg sync.WaitGroup
	defer wg.Wait()
	for i := range quotes {
		q := &quotes[i]
		if q.TradedAt == nil {
			continue
		}
		k := closeKey{q.Market, q.Code, tradingDay(q.Market, *q.TradedAt, zone)}
		p.closes.mu.Lock()
		known, ok := p.closes.known[k]
		p.closes.mu.Unlock()
		if ok {
			q.PrevClose = known
			continue
		}
		wg.Go(func() {
			c, err := p.prevClose(ctx, k, zone)
			if err != nil {
				slog.WarnContext(ctx, "no previous close", "market", k.market, "code", k.code, "err", err)
				return
			}
			q.PrevClose = c
			p.closes.remember(k, c)
		})
		select {
		case <-ctx.Done():
			return ctx.Err()
		case <-time.After(p.closeGap):
		}
	}
	return nil
}

// tradingDay is the date Toss files a trade under. Its US day opens at 20:00
// New York time on the evening before.
func tradingDay(m domain.Market, at time.Time, zone *time.Location) string {
	at = at.In(zone)
	if m == domain.MarketUS {
		// By the clock, not by adding hours: a day may have 23 or 25.
		if at.Hour() >= 20 {
			at = at.AddDate(0, 0, 1)
		}
	}
	return at.Format(time.DateOnly)
}

// prevClose finds the official close before a trading day, nil if there is none.
//
// Toss's prices carry no such close. US daily candles close with the regular
// session, but Korean ones close with the after-market at 20:00, so a Korean
// close is read from the minute candles. Checked against the base prices of
// Toss's rankings on 2026-12-22: 109 of 110 KR (the other had just listed) and
// 59 of 60 US (the other appears to be ex-dividend, which this does not adjust for).
func (p *Provider) prevClose(ctx context.Context, k closeKey, zone *time.Location) (*decimal.Decimal, error) {
	q := url.Values{"symbol": {k.code}, "interval": {"1d"}, "count": {"5"}, "adjusted": {"true"}}
	if k.market == domain.MarketKR {
		end, err := p.previousEnd(ctx, k.day)
		if err != nil {
			return nil, err
		}
		q.Set("interval", "1m")
		q.Set("count", "1")
		q.Set("before", end.Add(auctionDelay).In(zone).Format(time.RFC3339))
	} else {
		day, err := time.ParseInLocation(time.DateOnly, k.day, zone)
		if err != nil {
			return nil, err
		}
		q.Set("before", day.Format(time.RFC3339))
	}
	var page struct {
		Candles []candle `json:"candles"`
	}
	if err := p.get(ctx, "/api/v1/candles?"+q.Encode(), "", &page); err != nil {
		return nil, err
	}
	for _, c := range page.Candles { // newest first
		if c.Currency != k.market.Currency() || c.Close == nil || !c.Close.IsPositive() {
			return nil, fmt.Errorf("%w: unusable candle", marketdata.ErrUpstream)
		}
		if c.Time.In(zone).Format(time.DateOnly) < k.day {
			return c.Close, nil
		}
	}
	return nil, nil
}

// previousEnd is when the regular session before a Korean trading day ended.
// The calendar knows the days with shifted hours.
func (p *Provider) previousEnd(ctx context.Context, day string) (time.Time, error) {
	p.closes.mu.Lock()
	defer p.closes.mu.Unlock() // held while asking, so one day is asked for once
	if end, ok := p.closes.ends[day]; ok {
		return end, nil
	}
	var res struct {
		Previous struct {
			Integrated struct {
				Regular struct {
					End time.Time `json:"endTime"`
				} `json:"regularMarket"`
			} `json:"integrated"`
		} `json:"previousBusinessDay"`
	}
	if err := p.get(ctx, "/api/v1/market-calendar/KR?date="+day, "", &res); err != nil {
		return time.Time{}, err
	}
	end := res.Previous.Integrated.Regular.End
	if end.IsZero() {
		return time.Time{}, fmt.Errorf("%w: calendar without the session before %s", marketdata.ErrUpstream, day)
	}
	if p.closes.ends == nil {
		p.closes.ends = map[string]time.Time{}
	}
	p.closes.ends[day] = end
	return end, nil
}

func (c *closes) remember(k closeKey, v *decimal.Decimal) {
	c.mu.Lock()
	defer c.mu.Unlock()
	if c.known == nil {
		c.known = map[closeKey]*decimal.Decimal{}
	}
	oldest := time.Now().Add(-keepCloses).Format(time.DateOnly)
	for old := range c.known {
		if old.day < oldest && old.day < k.day {
			delete(c.known, old)
		}
	}
	c.known[k] = v
}
