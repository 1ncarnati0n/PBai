package toss

import (
	"context"
	"fmt"
	"strings"
	"time"

	"github.com/1ncarnati0n/PBai_backEnd/internal/domain"
	"github.com/1ncarnati0n/PBai_backEnd/internal/marketdata"
)

var exchanges = []struct {
	name   string
	market domain.Market
}{
	{"KOSPI", domain.MarketKR}, {"KOSDAQ", domain.MarketKR}, {"KR_ETC", domain.MarketKR},
	{"NYSE", domain.MarketUS}, {"NASDAQ", domain.MarketUS}, {"AMEX", domain.MarketUS}, {"US_ETC", domain.MarketUS},
}

// listGap spaces the listing calls: Toss allows one a second.
const listGap = 1100 * time.Millisecond

// Securities downloads every exchange's active listings, about 16,000 in ten
// seconds. All or nothing: a missing exchange would look like missing stocks.
func (p *Provider) Securities(ctx context.Context) ([]domain.Security, error) {
	var out []domain.Security
	for i, e := range exchanges {
		if i > 0 {
			select {
			case <-ctx.Done():
				return nil, ctx.Err()
			case <-time.After(p.listGap):
			}
		}
		var rows []struct {
			Symbol string `json:"symbol"`
			Name   string `json:"name"`
			Kind   string `json:"securityType"`
		}
		if err := p.get(ctx, "/api/v1/stocks/all?market="+e.name, "", &rows); err != nil {
			return nil, err
		}
		// The "other" exchanges can be empty; a main one cannot.
		if len(rows) == 0 && !strings.HasSuffix(e.name, "_ETC") {
			return nil, fmt.Errorf("%w: no listings for %s", marketdata.ErrUpstream, e.name)
		}
		for _, r := range rows {
			if r.Symbol == "" {
				return nil, fmt.Errorf("%w: %s listing without a symbol", marketdata.ErrUpstream, e.name)
			}
			name := strings.TrimSpace(r.Name)
			if name == "" {
				name = r.Symbol
			}
			out = append(out, domain.Security{Market: e.market, Code: r.Symbol, Name: name, Exchange: e.name, Kind: r.Kind})
		}
	}
	return out, nil
}
