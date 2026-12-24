// Package mock is the MOCK provider: eight holdings ported from legacy-rust
// pbai-toss/src/lib.rs:566-575, with switches for the cash and FX failures.
package mock

import (
	"context"
	"errors"
	"fmt"
	"time"

	"github.com/shopspring/decimal"

	"github.com/1ncarnati0n/PBai_backEnd/internal/domain"
	"github.com/1ncarnati0n/PBai_backEnd/internal/marketdata"
)

var errLookup = errors.New("mock lookup failure")

type Provider struct {
	Fx         decimal.Decimal
	FxFails    bool
	CashFails  map[domain.Currency]bool
	CashAmount map[domain.Currency]decimal.Decimal // overrides the default; 0 is a real zero
	Now        func() time.Time                    // for DailyBars; nil is the real clock
}

// New uses USD/KRW 1400, the rate of user-flows task A (total 38,883,100 KRW).
func New() *Provider { return &Provider{Fx: decimal.NewFromInt(1400)} }

func d(s string) decimal.Decimal { return decimal.RequireFromString(s) }

// ref is the mock account's handle, like the sequence number Toss gives an account.
const ref = "1"

func (p *Provider) Accounts(context.Context) ([]marketdata.AccountRef, error) {
	return []marketdata.AccountRef{{Ref: ref, Masked: "1234***8901"}}, nil
}

func (p *Provider) Read(_ context.Context, account string) (domain.Snapshot, error) {
	if account != ref {
		return domain.Snapshot{}, fmt.Errorf("mock: no account %q", account)
	}
	one := d("1")
	h := func(m domain.Market, code, name string, cur domain.Currency, qty, avg, last, eval, pl, daily string) domain.Holding {
		day, left := d(daily), d(pl).Sub(d(eval).Mul(d("0.002")))
		return domain.Holding{Market: m, Code: code, Name: name, Currency: cur,
			Quantity: d(qty), AvgPrice: d(avg), LastPrice: d(last), Evaluation: d(eval), Purchase: d(qty).Mul(d(avg)), ProfitLoss: d(pl), Leverage: &one,
			DailyProfitLoss: &day, ProfitLossAfterCost: &left}
	}
	kr, us := domain.MarketKR, domain.MarketUS
	var fxErr error
	if p.FxFails {
		fxErr = errLookup
	}
	fx := marketdata.FxItem(marketdata.Quote{Base: "USD", Quote: "KRW", Rate: p.Fx}, fxErr, p.Fx)
	return domain.Snapshot{
		Source: "mock",
		Holdings: []domain.Holding{
			h(kr, "005930", "삼성전자", domain.KRW, "45", "68000", "73500", "3307500", "247500", "45000"),
			h(kr, "000660", "SK하이닉스", domain.KRW, "12", "175000", "198000", "2376000", "276000", "-24000"),
			h(kr, "360750", "TIGER 미국S&P500", domain.KRW, "320", "18200", "20650", "6608000", "784000", "32000"),
			h(kr, "379810", "KODEX 미국나스닥100(H)", domain.KRW, "140", "14900", "16100", "2254000", "168000", "14000"),
			h(us, "VOO", "Vanguard S&P 500 ETF", domain.USD, "10", "480.00", "542.50", "5425.00", "625.00", "12.50"),
			h(us, "QQQM", "Invesco NASDAQ 100 ETF", domain.USD, "14", "192.00", "214.00", "2996.00", "308.00", "-7.00"),
			h(us, "NVDA", "NVIDIA Corporation", domain.USD, "18", "118.00", "139.50", "2511.00", "387.00", "27.00"),
			h(us, "MSFT", "Microsoft Corporation", domain.USD, "4", "410.00", "438.00", "1752.00", "112.00", "4.00"),
		},
		Items: append(marketdata.CashItems(p.cash(domain.KRW, "3500000"), p.cash(domain.USD, "2200.00")), fx),
	}, nil
}

func (p *Provider) cash(c domain.Currency, def string) marketdata.CashLookup {
	l := marketdata.CashLookup{Currency: c, Amount: d(def)}
	if v, ok := p.CashAmount[c]; ok {
		l.Amount = v
	}
	if p.CashFails[c] {
		l.Err = errLookup
	}
	return l
}
