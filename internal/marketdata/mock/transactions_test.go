package mock

import (
	"context"
	"testing"

	"github.com/shopspring/decimal"

	"github.com/1ncarnati0n/PBai_backEnd/internal/domain"
)

// The made-up record must explain the made-up account, or the screens would contradict each other.
func TestTransactionsAddUpToTheAccount(t *testing.T) {
	p := New()
	snap, err := p.Read(context.Background(), ref)
	if err != nil {
		t.Fatal(err)
	}
	rows, _, err := p.Transactions(context.Background(), ref)
	if err != nil {
		t.Fatal(err)
	}
	cash, shares := map[domain.Currency]decimal.Decimal{}, map[string]decimal.Decimal{}
	for i, r := range rows {
		if i > 0 && r.Date > rows[i-1].Date {
			t.Errorf("row %d is newer than the one before", i)
		}
		switch r.Type {
		case domain.TxBuy:
			shares[r.Code] = shares[r.Code].Add(*r.Quantity)
			fallthrough
		case domain.TxWithdrawal, domain.TxExchangeOut:
			cash[r.Currency] = cash[r.Currency].Sub(*r.Net)
		default:
			cash[r.Currency] = cash[r.Currency].Add(*r.Net)
		}
	}
	for _, c := range domain.CashCurrencies {
		if want, _ := snap.CashFor(c); !cash[c].Equal(want) {
			t.Errorf("%s cash = %s, want %s", c, cash[c], want)
		}
	}
	for _, h := range snap.Holdings {
		if !shares[h.Code].Equal(h.Quantity) {
			t.Errorf("%s = %s, want %s", h.Code, shares[h.Code], h.Quantity)
		}
	}
}
