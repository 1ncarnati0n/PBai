package mock

import (
	"context"
	"fmt"
	"hash/fnv"
	"slices"
	"time"

	"github.com/shopspring/decimal"

	"github.com/1ncarnati0n/PBai_backEnd/internal/domain"
	"github.com/1ncarnati0n/PBai_backEnd/internal/marketdata"
)

const (
	barCount = 1000
	// ShortCode is listed too recently for the longest moving average.
	ShortCode = "379810"
	shortBars = 90
	// HaltedCode has one halted day: flat prices, no volume.
	HaltedCode = "000660"
	haltedBack = 30
)

// DailyBars invents a repeatable series for each mock listing: weekdays up to
// today, walking back from its last price.
func (p *Provider) DailyBars(ctx context.Context, m domain.Market, code string) (domain.BarSet, error) {
	all, err := p.listings(ctx)
	if err != nil {
		return domain.BarSet{}, err
	}
	i := slices.IndexFunc(all, func(l listing) bool { return l.Market == m && l.Code == code })
	if i < 0 {
		return domain.BarSet{}, marketdata.ErrUnknownSymbol
	}
	zone, err := m.Zone()
	if err != nil {
		return domain.BarSet{}, err
	}
	places, n := int32(0), barCount
	if m == domain.MarketUS {
		places = 2
	}
	if code == ShortCode {
		n = shortBars
	}
	now := p.Now
	if now == nil {
		now = time.Now
	}
	price := all[i].last
	bars := make([]domain.Bar, 0, n)
	for day := now().In(zone); len(bars) < n; day = day.AddDate(0, 0, -1) {
		if day.Weekday() == time.Saturday || day.Weekday() == time.Sunday {
			continue
		}
		date := day.Format(time.DateOnly)
		b := domain.Bar{Date: date, Open: price, High: price, Low: price, Close: price}
		if code != HaltedCode || len(bars) != haltedBack {
			h := fnv.New64a()
			fmt.Fprint(h, code, date)
			r := h.Sum64()
			permille := func(shift, span uint) decimal.Decimal { return decimal.New(int64(r>>shift%uint64(span)), -3) }
			one := decimal.NewFromInt(1)
			b.Open = price.Mul(one.Add(permille(0, 31)).Sub(decimal.New(15, -3))).Round(places) // -1.5%..+1.5%
			b.High = decimal.Max(b.Open, price).Mul(one.Add(permille(16, 11))).Round(places)
			b.Low = decimal.Min(b.Open, price).Mul(one.Sub(permille(32, 11))).Round(places)
			b.Volume = decimal.NewFromInt(int64(100_000 + r%900_000))
		}
		bars = append(bars, b)
		price = b.Open
	}
	slices.Reverse(bars)
	return domain.BarSet{Provider: "mock", Adjusted: true, Bars: bars}, marketdata.CheckBars(bars)
}

func (p *Provider) RecentBars(ctx context.Context, m domain.Market, code string) (domain.BarSet, error) {
	s, err := p.DailyBars(ctx, m, code)
	if err == nil {
		s.Bars = s.Bars[max(0, len(s.Bars)-marketdata.RecentCount):]
	}
	return s, err
}
