package mock

import (
	"context"

	"github.com/shopspring/decimal"

	"github.com/1ncarnati0n/PBai_backEnd/internal/domain"
)

type listing struct {
	domain.Security
	last decimal.Decimal
}

// listings are the holdings plus a few securities the account does not hold.
func (p *Provider) listings(ctx context.Context) ([]listing, error) {
	snap, err := p.Read(ctx, ref)
	if err != nil {
		return nil, err
	}
	etf := map[string]bool{"360750": true, "379810": true, "VOO": true, "QQQM": true}
	var out []listing
	for _, h := range snap.Holdings {
		s := domain.Security{Market: h.Market, Code: h.Code, Name: h.Name, Exchange: "KOSPI", Kind: "STOCK"}
		if h.Market == domain.MarketUS {
			s.Exchange = "NASDAQ"
		}
		if h.Code == "VOO" {
			s.Exchange = "AMEX"
		}
		if etf[h.Code] {
			s.Kind = "ETF"
		}
		out = append(out, listing{s, h.LastPrice})
	}
	return append(out,
		listing{domain.Security{Market: domain.MarketKR, Code: "035420", Name: "NAVER", Exchange: "KOSPI", Kind: "STOCK"}, d("212500")},
		listing{domain.Security{Market: domain.MarketKR, Code: "069500", Name: "KODEX 200", Exchange: "KOSPI", Kind: "ETF"}, d("38500")},
		listing{domain.Security{Market: domain.MarketUS, Code: "SPY", Name: "SPDR S&P 500 ETF", Exchange: "AMEX", Kind: "ETF"}, d("590.20")},
		listing{domain.Security{Market: domain.MarketUS, Code: "AAPL", Name: "애플", Exchange: "NASDAQ", Kind: "STOCK"}, d("245.10")},
		// What paper runs of strategies follow.
		listing{domain.Security{Market: domain.MarketUS, Code: "VTI", Name: "Vanguard Total Stock Market ETF", Exchange: "AMEX", Kind: "ETF"}, d("330.40")},
		listing{domain.Security{Market: domain.MarketUS, Code: "VEA", Name: "Vanguard FTSE Developed Markets ETF", Exchange: "AMEX", Kind: "ETF"}, d("62.15")},
		listing{domain.Security{Market: domain.MarketUS, Code: "IEF", Name: "iShares 7-10 Year Treasury Bond ETF", Exchange: "NASDAQ", Kind: "ETF"}, d("96.80")},
		listing{domain.Security{Market: domain.MarketUS, Code: "BIL", Name: "SPDR Bloomberg 1-3 Month T-Bill ETF", Exchange: "AMEX", Kind: "ETF"}, d("91.60")},
	), nil
}

func (p *Provider) Securities(ctx context.Context) ([]domain.Security, error) {
	all, err := p.listings(ctx)
	out := make([]domain.Security, len(all))
	for i, l := range all {
		out[i] = l.Security
	}
	return out, err
}
