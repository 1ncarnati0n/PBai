package toss

import (
	"context"
	"log/slog"
	"net/url"
	"slices"
	"strings"

	"github.com/shopspring/decimal"

	"github.com/1ncarnati0n/PBai_backEnd/internal/domain"
)

// maxLeverage bounds a believable factor. Toss lists some plain funds (CLSE
// and eight more on 2026-12-22) with 89.
var maxLeverage = decimal.NewFromInt(5)

// addLeverage fills Leverage. The holdings are worth storing without it, so a
// failure leaves the factors unknown.
func (p *Provider) addLeverage(ctx context.Context, holdings []domain.Holding) {
	for chunk := range slices.Chunk(holdings, 200) {
		codes := make([]string, len(chunk))
		for i, h := range chunk {
			codes[i] = h.Code
		}
		var rows []struct {
			Symbol string           `json:"symbol"`
			Kind   string           `json:"securityType"`
			Factor *decimal.Decimal `json:"leverageFactor"`
		}
		if err := p.get(ctx, "/api/v1/stocks?"+url.Values{"symbols": {strings.Join(codes, ",")}}.Encode(), "", &rows); err != nil {
			slog.WarnContext(ctx, "no leverage factors", "err", err)
			continue
		}
		for _, r := range rows {
			if i := slices.Index(codes, r.Symbol); i >= 0 {
				chunk[i].Leverage = leverage(r.Kind, r.Factor)
			}
		}
	}
}

// leverage is nil when unknown. Toss gives factors to funds only, so a share
// without one is 1, but a fund without one is not.
func leverage(kind string, factor *decimal.Decimal) *decimal.Decimal {
	if factor == nil {
		switch kind {
		case "STOCK", "FOREIGN_STOCK", "DEPOSITARY_RECEIPT", "REIT", "INFRASTRUCTURE_FUND":
			one := decimal.NewFromInt(1)
			return &one
		}
		return nil
	}
	if factor.IsZero() || factor.Abs().GreaterThan(maxLeverage) {
		return nil
	}
	return factor
}
