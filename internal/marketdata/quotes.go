package marketdata

import (
	"context"

	"github.com/1ncarnati0n/PBai_backEnd/internal/domain"
)

// QuoteReader reads current prices of one market. Codes the provider does not
// know are left out; a close it cannot give leaves PrevClose nil.
type QuoteReader interface {
	Quotes(ctx context.Context, m domain.Market, codes []string) ([]domain.Quote, error)
}
