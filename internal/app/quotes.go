package app

import (
	"context"
	"time"

	"github.com/shopspring/decimal"

	"github.com/1ncarnati0n/PBai_backEnd/internal/classify"
	"github.com/1ncarnati0n/PBai_backEnd/internal/domain"
)

type QuoteView struct {
	Market        domain.Market    `json:"market" enum:"KR,US"`
	Code          string           `json:"code"`
	Currency      domain.Currency  `json:"currency" enum:"KRW,USD"`
	Last          decimal.Decimal  `json:"last" doc:"Last trade, extended hours included"`
	TradedAt      *time.Time       `json:"tradedAt" nullable:"true" doc:"Null when the provider gives no time"`
	PrevClose     *decimal.Decimal `json:"prevClose" nullable:"true" doc:"Regular-session close of the trading day before tradedAt; null when unknown"`
	Change        *decimal.Decimal `json:"change" nullable:"true" doc:"last - prevClose"`
	ChangeRatePct *decimal.Decimal `json:"changeRatePct" nullable:"true" doc:"change / prevClose, in percent"`
}

type Quotes struct {
	AsOf   time.Time   `json:"asOf" doc:"When the prices were asked for"`
	Quotes []QuoteView `json:"quotes" doc:"In watchlist order; a security the provider has no price for is left out"`
}

// WatchQuotes reads the watchlist's current prices from the provider and
// stores nothing. Overlapping calls share one read.
func (s *Securities) WatchQuotes(ctx context.Context) (Quotes, error) {
	if s.quotes == nil {
		return Quotes{}, ErrUnavailable
	}
	// Read before joining: a call made after an item was added must not join a
	// read that began without it.
	items, err := s.store.Watchlist(ctx)
	if err != nil {
		return Quotes{}, err
	}
	key := ""
	for _, w := range items {
		key += string(w.Market) + "/" + w.Code + " "
	}
	shared := context.WithoutCancel(ctx)
	done := s.quoting.DoChan(key, func() (any, error) { return s.readQuotes(shared, items) })
	select {
	case <-ctx.Done():
		return Quotes{}, ctx.Err()
	case r := <-done:
		if r.Err != nil {
			return Quotes{}, r.Err
		}
		return r.Val.(Quotes), nil
	}
}

func (s *Securities) readQuotes(ctx context.Context, items []domain.WatchItem) (Quotes, error) {
	ctx, cancel := context.WithTimeout(ctx, captureTimeout)
	defer cancel()
	out := Quotes{AsOf: s.now().UTC(), Quotes: []QuoteView{}}
	codes := map[domain.Market][]string{}
	for _, w := range items {
		codes[w.Market] = append(codes[w.Market], w.Code)
	}
	found := map[classify.Key]domain.Quote{}
	for m, list := range codes {
		quotes, err := s.quotes.Quotes(ctx, m, list)
		if err != nil {
			return Quotes{}, err
		}
		for _, q := range quotes {
			found[classify.KeyOf(q.Market, q.Code)] = q
		}
	}
	for _, w := range items {
		if q, ok := found[classify.KeyOf(w.Market, w.Code)]; ok {
			out.Quotes = append(out.Quotes, quoteView(q))
		}
	}
	return out, nil
}

func quoteView(q domain.Quote) QuoteView {
	v := QuoteView{Market: q.Market, Code: q.Code, Currency: q.Market.Currency(), Last: q.Last, TradedAt: q.TradedAt, PrevClose: q.PrevClose}
	if q.PrevClose != nil && q.PrevClose.IsPositive() {
		change := q.Last.Sub(*q.PrevClose)
		rate := change.Mul(decimal.NewFromInt(100)).Div(*q.PrevClose)
		v.Change, v.ChangeRatePct = &change, &rate
	}
	return v
}
