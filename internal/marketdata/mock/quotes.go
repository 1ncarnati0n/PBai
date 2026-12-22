package mock

import (
	"context"
	"errors"
	"time"

	"github.com/1ncarnati0n/PBai_backEnd/internal/domain"
	"github.com/1ncarnati0n/PBai_backEnd/internal/marketdata"
)

// Quotes agree with DailyBars: the last bar's close against the one before.
func (p *Provider) Quotes(ctx context.Context, m domain.Market, codes []string) ([]domain.Quote, error) {
	now := time.Now()
	if p.Now != nil {
		now = p.Now()
	}
	var out []domain.Quote
	for _, code := range codes {
		s, err := p.DailyBars(ctx, m, code)
		if errors.Is(err, marketdata.ErrUnknownSymbol) {
			continue
		}
		if err != nil {
			return nil, err
		}
		n := len(s.Bars)
		out = append(out, domain.Quote{Market: m, Code: code, Last: s.Bars[n-1].Close, TradedAt: &now, PrevClose: &s.Bars[n-2].Close})
	}
	return out, nil
}
