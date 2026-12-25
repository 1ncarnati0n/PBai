package mock

import (
	"context"
	"fmt"
	"slices"
	"strings"
	"time"

	"github.com/shopspring/decimal"

	"github.com/1ncarnati0n/PBai_backEnd/internal/domain"
)

// Transactions tells how the mock account came to be: its rows add up to
// exactly the holdings and cash that Read gives.
func (p *Provider) Transactions(_ context.Context, account string) ([]domain.Transaction, bool, error) {
	if account != ref {
		return nil, false, fmt.Errorf("mock: no account %q", account)
	}
	var out []domain.Transaction
	add := func(date string, kind domain.TransactionType, c domain.Currency, net, rate string, more ...func(*domain.Transaction)) {
		at, err := time.Parse(time.RFC3339, date+"T06:30:00+09:00")
		if err != nil {
			panic(err)
		}
		amount := d(net)
		t := domain.Transaction{Type: kind, Market: domain.MarketKR, Currency: c, Net: &amount, Date: date, Settled: true, At: &at}
		if c == domain.USD {
			t.Market = domain.MarketUS
			r := d(rate)
			t.Rate = &r
		}
		for _, f := range more {
			f(&t)
		}
		out = append(out, t)
	}
	stock := func(code string) func(*domain.Transaction) {
		return func(t *domain.Transaction) { t.Code, t.AssetClass = code, "STOCK" }
	}
	buy := func(date string, c domain.Currency, code, qty, price, fee, rate string) {
		q, unit := d(qty), d(price)
		add(date, domain.TxBuy, c, q.Mul(unit).Add(d(fee)).String(), rate, stock(code), func(t *domain.Transaction) {
			t.Quantity, t.Price, t.Commission = &q, &unit, d(fee)
		})
	}
	tax := func(v string) func(*domain.Transaction) { return func(t *domain.Transaction) { t.Tax = d(v) } }

	add("2025-03-04", domain.TxDeposit, domain.KRW, "20000000", "")
	buy("2025-03-07", domain.KRW, "005930", "45", "68000", "459", "")
	buy("2025-03-07", domain.KRW, "360750", "320", "18200", "874", "")
	add("2025-04-02", domain.TxExchangeOut, domain.KRW, "10044000", "")
	add("2025-04-02", domain.TxExchangeIn, domain.USD, "7440", "1350")
	buy("2025-04-08", domain.USD, "VOO", "10", "480.00", "4.80", "1350")
	buy("2025-04-09", domain.USD, "NVDA", "18", "118.00", "2.12", "1352")
	add("2026-02-03", domain.TxDeposit, domain.KRW, "15000000", "")
	buy("2026-02-06", domain.KRW, "000660", "12", "175000", "315", "")
	buy("2026-02-06", domain.KRW, "379810", "140", "14900", "312", "")
	add("2026-02-10", domain.TxExchangeOut, domain.KRW, "8100000", "")
	add("2026-02-10", domain.TxExchangeIn, domain.USD, "6000", "1350")
	buy("2026-02-12", domain.USD, "QQQM", "14", "192.00", "2.69", "1351")
	buy("2026-02-12", domain.USD, "MSFT", "4", "410.00", "1.64", "1351")
	add("2026-04-17", domain.TxDividend, domain.KRW, "42300", "", stock("005930"), tax("7700"))
	add("2026-07-02", domain.TxDividend, domain.USD, "23.25", "1390", stock("VOO"), tax("4.10"))
	add("2026-08-04", domain.TxWithdrawal, domain.KRW, "326340", "")
	slices.SortStableFunc(out, func(a, b domain.Transaction) int { return strings.Compare(b.Date, a.Date) })
	return out, false, nil
}

func (p *Provider) Commissions(context.Context, string) ([]domain.Commission, error) {
	return []domain.Commission{
		{Market: domain.MarketKR, RatePct: decimal.RequireFromString("0.015")},
		{Market: domain.MarketUS, RatePct: decimal.RequireFromString("0.1")},
	}, nil
}
