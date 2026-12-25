package analytics

import (
	"testing"
	"time"

	"github.com/shopspring/decimal"

	"github.com/1ncarnati0n/PBai_backEnd/internal/domain"
)

func TestComputeLedger(t *testing.T) {
	day := func(s string) *time.Time { v, _ := time.Parse(time.DateOnly, s); return &v }
	amount := func(s string) *decimal.Decimal { v := d(s); return &v }
	row := func(kind domain.TransactionType, date, net string, more ...func(*domain.Transaction)) domain.Transaction {
		x := domain.Transaction{Type: kind, Currency: domain.KRW, Net: amount(net), Date: date, Settled: true, At: day(date)}
		for _, f := range more {
			f(&x)
		}
		return x
	}
	usd := func(rate string) func(*domain.Transaction) {
		return func(x *domain.Transaction) {
			if x.Currency = domain.USD; rate != "" {
				x.Rate = amount(rate)
			}
		}
	}
	bond := func(qty string) func(*domain.Transaction) {
		return func(x *domain.Transaction) { x.AssetClass, x.ISIN, x.Quantity = "BOND", "US912810TV08", amount(qty) }
	}
	rows := []domain.Transaction{
		row(domain.TxDeposit, "2025-05-01", "1000000"),
		row(domain.TxDeposit, "2026-01-02", "100", usd("1400")),
		row(domain.TxWithdrawal, "2026-02-02", "50000"),
		row(domain.TxWithdrawal, "2026-02-03", "30000", func(x *domain.Transaction) { x.Cancelled = true }), // the money came back
		row(domain.TxDividend, "2026-03-01", "10", usd("1300"), func(x *domain.Transaction) { x.Tax = d("2") }),
		row(domain.TxBuy, "2026-03-02", "100150", func(x *domain.Transaction) { x.Commission = d("150") }),
		row(domain.TxFee, "2026-03-03", "500"),
		// A bond's redemption is not money put in, and its tax row repeats the tax.
		row(domain.TxDeposit, "2026-04-01", "985", usd("1400"), func(x *domain.Transaction) { x.AssetClass = "BOND" }),
		row(domain.TxWithdrawal, "2026-04-01", "700", func(x *domain.Transaction) { x.AssetClass, x.Tax = "BOND", d("700") }),
		row(domain.TxExchangeOut, "2026-04-02", "999999"),
		row(domain.TxDeposit, "2026-12-31", "7777777"),                                                       // after asOf
		{Type: domain.TxBuy, Currency: domain.KRW, Net: amount("5"), Commission: d("5"), Date: "2026-12-26"}, // not settled
	}
	l := ComputeLedger(rows, *day("2026-12-24"))
	eq(t, "paid in", l.Total.PaidInKRW, "1140000")
	eq(t, "withdrawn", l.Total.WithdrawnKRW, "20000")
	eq(t, "net", l.Total.NetPaidInKRW, "1120000")
	eq(t, "dividends", l.Total.DividendsKRW, "13000")
	eq(t, "costs", l.Total.CostsKRW, "3950") // 2600 + 150 + 500 + 700
	if len(l.Years) != 2 || l.Years[0].Year != "2026" || l.Years[1].Year != "2025" {
		t.Fatalf("years = %+v", l.Years)
	}
	eq(t, "2026 net", l.Years[0].NetPaidInKRW, "120000")
	if l.Unconverted+l.UnpricedMoves+l.UnknownRows != 0 || l.HiddenAssets {
		t.Errorf("nothing is missing here: %+v", l)
	}

	l = ComputeLedger([]domain.Transaction{
		row(domain.TxDeposit, "2026-01-02", "100", usd("")),
		row(domain.TxOther, "2026-01-02", "1"),
		{Type: domain.TxSecurityIn, Currency: domain.USD, AssetClass: "STOCK", Quantity: amount("1"), Date: "2026-01-02", Settled: true},
		row(domain.TxBuy, "2026-01-02", "985", usd("1400"), bond("2")),
		row(domain.TxSell, "2026-01-03", "985", usd("1400"), bond("1")),
	}, *day("2026-12-24"))
	if l.Unconverted != 1 || l.UnpricedMoves != 1 || l.UnknownRows != 1 || !l.HiddenAssets {
		t.Errorf("gaps = %+v", l)
	}
}
