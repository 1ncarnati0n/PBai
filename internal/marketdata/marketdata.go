// Package marketdata is the provider interface (mock, later toss and kis) and
// the response checks every provider runs, so MOCK exercises the LIVE paths.
package marketdata

import (
	"context"
	"strings"

	"github.com/shopspring/decimal"

	"github.com/1ncarnati0n/PBai_backEnd/internal/domain"
)

type Provider interface {
	// Snapshot reads the account. A failed cash or FX lookup is not an error:
	// it shows up as a missing cash entry or a fallback rate.
	Snapshot(ctx context.Context) (domain.Snapshot, error)
}

// USD/KRW has stayed within about 700..2000 since 1997. The range rejects an
// inverted quote (~0.0007) and most wrong pairs (USD/JPY ~150).
var fxMin, fxMax = decimal.NewFromInt(500), decimal.NewFromInt(5000)

// Quote is a provider's exchange-rate answer.
type Quote struct {
	Base, Quote string
	Rate        decimal.Decimal
}

// FxFromQuote accepts a USD/KRW quote in range; otherwise (or on err) it
// returns fallback marked as an estimate.
func FxFromQuote(q Quote, err error, fallback decimal.Decimal) (decimal.Decimal, domain.FxSource) {
	ok := err == nil &&
		strings.EqualFold(strings.TrimSpace(q.Base), "USD") && strings.EqualFold(strings.TrimSpace(q.Quote), "KRW") &&
		q.Rate.GreaterThanOrEqual(fxMin) && q.Rate.LessThanOrEqual(fxMax)
	if !ok {
		return fallback, domain.FxConfigFallback
	}
	return q.Rate, domain.FxFetched
}

// CashLookup is one currency's buying-power answer.
type CashLookup struct {
	Currency domain.Currency
	Amount   decimal.Decimal
	Err      error
}

// FetchedCash keeps only the lookups that succeeded for their own currency;
// a failed one is left out so it reads as missing, never as 0.
func FetchedCash(lookups ...CashLookup) []domain.Cash {
	out := []domain.Cash{}
	for _, l := range lookups {
		if l.Err == nil {
			out = append(out, domain.Cash{Currency: l.Currency, Amount: l.Amount})
		}
	}
	return out
}
