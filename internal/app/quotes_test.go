package app

import (
	"context"
	"errors"
	"testing"

	"github.com/shopspring/decimal"

	"github.com/1ncarnati0n/PBai_backEnd/internal/domain"
	"github.com/1ncarnati0n/PBai_backEnd/internal/marketdata"
)

type quoted struct {
	listed
	quotes map[domain.Market][]domain.Quote
	err    error
}

func (q *quoted) Quotes(_ context.Context, m domain.Market, _ []string) ([]domain.Quote, error) {
	return q.quotes[m], q.err
}

func TestWatchQuotes(t *testing.T) {
	dec := decimal.RequireFromString
	p := &quoted{listed: listed{all: []domain.Security{
		sec(domain.MarketUS, "SPY", "S&P", "ETF"), sec(domain.MarketKR, "005930", "삼성전자", "STOCK"),
		sec(domain.MarketKR, "273940", "신규", "STOCK"), sec(domain.MarketUS, "GONE", "gone", "STOCK"),
	}}}
	s := NewSecurities(p, p, newStore(t))
	if q, err := s.WatchQuotes(ctx); err != nil || q.Quotes == nil || len(q.Quotes) != 0 {
		t.Fatalf("empty list: %+v, %v", q, err)
	}
	for _, w := range p.all {
		if err := s.Watch(ctx, w.Market, w.Code); err != nil {
			t.Fatal(err)
		}
	}
	prev := dec("185600")
	p.quotes = map[domain.Market][]domain.Quote{
		domain.MarketUS: {{Market: domain.MarketUS, Code: "SPY", Last: dec("731.48"), PrevClose: new(dec("731.48"))}},
		domain.MarketKR: {{Market: domain.MarketKR, Code: "273940", Last: dec("9000")}, {Market: domain.MarketKR, Code: "005930", Last: dec("177600"), PrevClose: &prev}},
	}
	got, err := s.WatchQuotes(ctx)
	if err != nil || len(got.Quotes) != 3 || got.Quotes[0].Code != "SPY" || got.Quotes[1].Code != "005930" {
		t.Fatalf("%+v, %v", got, err)
	}
	if q := got.Quotes[0]; !q.Change.IsZero() || !q.ChangeRatePct.IsZero() {
		t.Errorf("unchanged is 0, not unknown: %+v", q)
	}
	if q := got.Quotes[1]; q.Change.String() != "-8000" || q.ChangeRatePct.StringFixed(2) != "-4.31" { // KIS reports -4.31 too
		t.Errorf("%s, %s", q.Change, q.ChangeRatePct)
	}
	if q := got.Quotes[2]; q.Change != nil || q.ChangeRatePct != nil {
		t.Errorf("an unknown close gave a change: %+v", q)
	}
	p.err = marketdata.ErrUpstream
	if _, err := s.WatchQuotes(ctx); !errors.Is(err, ErrUpstream) {
		t.Errorf("err = %v", err)
	}
	if _, err := NewSecurities(nil, nil, s.store).WatchQuotes(ctx); !errors.Is(err, ErrUnavailable) {
		t.Errorf("no provider: %v", err)
	}
}
