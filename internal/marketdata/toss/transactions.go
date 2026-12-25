package toss

import (
	"context"
	"fmt"
	"net/url"
	"time"

	"github.com/shopspring/decimal"

	"github.com/1ncarnati0n/PBai_backEnd/internal/domain"
	"github.com/1ncarnati0n/PBai_backEnd/internal/marketdata"
)

const (
	// pageGap spaces the pages: Toss does not publish this group's limit.
	pageGap = 250 * time.Millisecond
	// maxTxPages of 100 rows each fit in the caller's timeout.
	maxTxPages = 100
)

var transactionTypes = map[string]domain.TransactionType{
	"BUY": domain.TxBuy, "SELL": domain.TxSell,
	"SECURITIES_TRANSFER_IN": domain.TxSecurityIn, "SECURITIES_TRANSFER_OUT": domain.TxSecurityOut,
	"DEPOSIT": domain.TxDeposit, "WITHDRAWAL": domain.TxWithdrawal,
	"EXCHANGE_IN": domain.TxExchangeIn, "EXCHANGE_OUT": domain.TxExchangeOut,
	"DIVIDEND": domain.TxDividend, "INTEREST": domain.TxInterest, "FEE": domain.TxFee,
}

type transaction struct {
	Type       string           `json:"transactionType"`
	Market     string           `json:"marketCountry"`
	Currency   string           `json:"currency"`
	Symbol     string           `json:"symbol"`
	AssetClass string           `json:"assetClass"`
	ISIN       string           `json:"isinCode"`
	Quantity   *decimal.Decimal `json:"quantity"`
	Price      *decimal.Decimal `json:"filledPrice"`
	Net        *decimal.Decimal `json:"netAmount"`
	Commission decimal.Decimal  `json:"commission"`
	Tax        decimal.Decimal  `json:"tax"`
	Rate       *decimal.Decimal `json:"exchangeRate"`
	Date       string           `json:"settlementDate"`
	Settled    *bool            `json:"settled"`
	At         *time.Time       `json:"transactionTime"`
	Cancelled  bool             `json:"isCancellation"`
}

// Transactions reads the whole record, unsettled rows included. truncated is
// true when it was longer than maxTxPages; the oldest rows are then missing.
func (p *Provider) Transactions(ctx context.Context, ref string) (out []domain.Transaction, truncated bool, err error) {
	cursor := ""
	for page := range maxTxPages {
		if page > 0 {
			select {
			case <-ctx.Done():
				return nil, false, ctx.Err()
			case <-time.After(p.pageGap):
			}
		}
		q := url.Values{"limit": {"100"}}
		if cursor != "" {
			q.Set("cursor", cursor)
		}
		var res struct {
			Rows    []transaction `json:"transactions"`
			Next    string        `json:"nextCursor"`
			HasNext *bool         `json:"hasNext"`
		}
		if err := p.get(ctx, "/api/v1/transactions?"+q.Encode(), ref, &res); err != nil {
			return nil, false, err
		}
		// A page can be short or empty and still have a next one.
		if res.HasNext == nil || *res.HasNext && (res.Next == "" || res.Next == cursor) {
			return nil, false, fmt.Errorf("%w: transactions page without a usable end", marketdata.ErrUpstream)
		}
		for _, r := range res.Rows {
			t, err := r.toDomain()
			if err != nil {
				return nil, false, fmt.Errorf("%w: %w", marketdata.ErrUpstream, err)
			}
			out = append(out, t)
		}
		if !*res.HasNext {
			return out, false, nil
		}
		cursor = res.Next
	}
	return out, true, nil
}

func (r transaction) toDomain() (domain.Transaction, error) {
	m, c := domain.Market(r.Market), domain.Currency(r.Currency)
	if !(m == domain.MarketKR && c == domain.KRW) && !(m == domain.MarketUS && c == domain.USD) {
		return domain.Transaction{}, fmt.Errorf("transaction: unsupported market %q with currency %q", r.Market, r.Currency)
	}
	if _, err := time.Parse(time.DateOnly, r.Date); err != nil || r.Settled == nil {
		return domain.Transaction{}, fmt.Errorf("%s transaction without a day or state", r.Type)
	}
	kind, ok := transactionTypes[r.Type]
	switch {
	case !ok:
		kind = domain.TxOther
	case r.Net == nil && kind != domain.TxSecurityIn && kind != domain.TxSecurityOut:
		return domain.Transaction{}, fmt.Errorf("%s transaction without an amount", r.Type)
	}
	return domain.Transaction{Type: kind, Market: m, Currency: c, Code: r.Symbol, ISIN: r.ISIN, AssetClass: r.AssetClass,
		Quantity: r.Quantity, Price: r.Price, Net: r.Net, Commission: r.Commission, Tax: r.Tax, Rate: r.Rate,
		Date: r.Date, Settled: *r.Settled, At: r.At, Cancelled: r.Cancelled}, nil
}

func (p *Provider) Commissions(ctx context.Context, ref string) ([]domain.Commission, error) {
	var rows []struct {
		Market string           `json:"marketCountry"`
		Rate   *decimal.Decimal `json:"commissionRate"`
		Until  string           `json:"endDate"`
	}
	if err := p.get(ctx, "/api/v1/commissions", ref, &rows); err != nil {
		return nil, err
	}
	var out []domain.Commission
	for _, r := range rows {
		if m := domain.Market(r.Market); r.Rate != nil && (m == domain.MarketKR || m == domain.MarketUS) {
			out = append(out, domain.Commission{Market: m, RatePct: r.Rate.Shift(2), Until: r.Until})
		}
	}
	return out, nil
}
