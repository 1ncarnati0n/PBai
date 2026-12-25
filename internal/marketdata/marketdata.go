// Package marketdata is the provider interface (mock, later toss and kis) and
// the response checks every provider runs, so MOCK exercises the LIVE paths.
package marketdata

import (
	"context"
	"strings"

	"github.com/shopspring/decimal"

	"github.com/1ncarnati0n/PBai_backEnd/internal/domain"
)

// AccountRef is an account as the provider lists it. Ref must not be the raw account number.
type AccountRef struct{ Ref, Masked string }

type AccountReader interface {
	Accounts(ctx context.Context) ([]AccountRef, error)
	// Read reads one account's holdings, cash and rate. A failed cash or FX
	// lookup is not an error: it comes back as a failed item.
	Read(ctx context.Context, ref string) (domain.Snapshot, error)
}

// TransactionReader reads what happened in an account.
type TransactionReader interface {
	// Transactions gives every row, unsettled ones first, then newest first.
	// truncated means the oldest are missing.
	Transactions(ctx context.Context, ref string) (rows []domain.Transaction, truncated bool, err error)
	Commissions(ctx context.Context, ref string) ([]domain.Commission, error)
}

// USD/KRW has stayed within about 700..2000 since 1997. The range rejects an
// inverted quote (~0.0007) and most wrong pairs (USD/JPY ~150).
var fxMin, fxMax = decimal.NewFromInt(500), decimal.NewFromInt(5000)

// Quote is a provider's exchange-rate answer.
type Quote struct {
	Base, Quote string
	Rate        decimal.Decimal
}

// FxItem accepts a USD/KRW quote in range; otherwise (or on err) the item is
// failed and carries the fallback rate, which reads as an estimate.
func FxItem(q Quote, err error, fallback decimal.Decimal) domain.Item {
	ok := err == nil &&
		strings.EqualFold(strings.TrimSpace(q.Base), "USD") && strings.EqualFold(strings.TrimSpace(q.Quote), "KRW") &&
		q.Rate.GreaterThanOrEqual(fxMin) && q.Rate.LessThanOrEqual(fxMax)
	switch {
	case ok:
		return domain.Item{Kind: domain.ItemFX, Status: domain.ItemOK, Value: &q.Rate}
	case err != nil:
		return domain.Item{Kind: domain.ItemFX, Status: domain.ItemFailed, Value: &fallback, Detail: "lookup failed, fallback rate used"}
	}
	return domain.Item{Kind: domain.ItemFX, Status: domain.ItemFailed, Value: &fallback, Detail: "quote rejected, fallback rate used"}
}

// CashLookup is one currency's buying-power answer.
type CashLookup struct {
	Currency domain.Currency
	Amount   decimal.Decimal
	Err      error
}

// CashItems gives one item per settlement currency. A currency nobody answered
// for is failed, never 0; two answers for one currency are a duplicate.
func CashItems(lookups ...CashLookup) []domain.Item {
	out := []domain.Item{}
	for _, c := range domain.CashCurrencies {
		item := domain.Item{Kind: domain.CashItem(c), Status: domain.ItemFailed, Detail: "lookup failed"}
		for _, l := range lookups {
			if l.Currency != c || l.Err != nil {
				continue
			}
			if item.Status != domain.ItemFailed {
				item = domain.Item{Kind: item.Kind, Status: domain.ItemDuplicate, Detail: "more than one entry"}
				break
			}
			item = domain.Item{Kind: item.Kind, Status: domain.ItemOK, Value: &l.Amount}
		}
		out = append(out, item)
	}
	return out
}
