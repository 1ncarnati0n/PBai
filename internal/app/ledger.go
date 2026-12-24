package app

import (
	"context"
	"fmt"
	"log/slog"
	"strings"
	"sync"
	"time"

	"github.com/shopspring/decimal"
	"golang.org/x/sync/singleflight"

	"github.com/1ncarnati0n/PBai_backEnd/internal/analytics"
	"github.com/1ncarnati0n/PBai_backEnd/internal/classify"
	"github.com/1ncarnati0n/PBai_backEnd/internal/domain"
	"github.com/1ncarnati0n/PBai_backEnd/internal/marketdata"
)

const (
	// ledgerAge is how long a read record is reused: a long one takes many calls.
	ledgerAge     = time.Minute
	ledgerTimeout = 90 * time.Second
)

// LedgerView is what went in and out of an account since it was opened.
type LedgerView struct {
	ReadAt    time.Time              `json:"readAt"`
	Truncated bool                   `json:"truncated" doc:"The record is too long to read whole; the oldest rows are missing from every sum"`
	Total     analytics.LedgerSum    `json:"total"`
	Years     []analytics.LedgerYear `json:"years" doc:"Newest first, by settlement day"`
	Gain      Gain                   `json:"gain"`
	Notices   []string               `json:"notices" doc:"What the sums leave out"`
	Fees      []domain.Commission    `json:"fees" doc:"The account's own trading fees; empty when they could not be read"`
	Entries   []LedgerEntry          `json:"entries" doc:"Not yet settled first, then newest first"`
}

// Gain is total assets less the money put in: price, currency, dividends and costs together.
type Gain struct {
	Decision Decision         `json:"decision"`
	AsOf     *time.Time       `json:"asOf,omitempty" doc:"The snapshot whose total was used"`
	TotalKRW *decimal.Decimal `json:"totalKrw" nullable:"true"`
	GainKRW  *decimal.Decimal `json:"gainKrw" nullable:"true" doc:"Null when withheld"`
}

type LedgerEntry struct {
	Type       domain.TransactionType `json:"type" enum:"buy,sell,security_in,security_out,deposit,withdrawal,exchange_in,exchange_out,dividend,interest,fee,other"`
	Date       string                 `json:"date" doc:"Settlement day in Korea; expected when not settled"`
	Settled    bool                   `json:"settled"`
	Cancelled  bool                   `json:"cancelled" doc:"Reverses a row that is no longer listed"`
	Market     domain.Market          `json:"market" enum:"KR,US"`
	Currency   domain.Currency        `json:"currency" enum:"KRW,USD"`
	Code       string                 `json:"code" doc:"Empty for cash and bonds"`
	Name       string                 `json:"name" doc:"The code or ISIN when the name is not known"`
	Quantity   *decimal.Decimal       `json:"quantity" nullable:"true"`
	Price      *decimal.Decimal       `json:"price" nullable:"true"`
	Net        *decimal.Decimal       `json:"net" nullable:"true" doc:"After commission and tax, without a sign; null for securities moved in or out"`
	Commission decimal.Decimal        `json:"commission"`
	Tax        decimal.Decimal        `json:"tax"`
}

type record struct {
	rows      []domain.Transaction
	truncated bool
	fees      []domain.Commission
	at        time.Time
}

// Ledger reads the account's transactions from the provider. It stores nothing.
type Ledger struct {
	provider   marketdata.TransactionReader
	portfolio  *Portfolio
	securities *Securities
	now        func() time.Time
	reads      singleflight.Group

	mu   sync.Mutex
	last map[string]record
}

// NewLedger accepts a nil provider: reads then return ErrUnavailable.
func NewLedger(p marketdata.TransactionReader, portfolio *Portfolio, securities *Securities) *Ledger {
	return &Ledger{provider: p, portfolio: portfolio, securities: securities, now: time.Now, last: map[string]record{}}
}

// read returns the newest stored snapshot and the provider's record.
func (s *Ledger) read(ctx context.Context, accountID string) (PortfolioView, record, error) {
	acc, err := s.portfolio.store.Account(ctx, accountID)
	if err != nil {
		return PortfolioView{}, record{}, err
	}
	if s.provider == nil {
		return PortfolioView{}, record{}, ErrUnavailable
	}
	r, err := s.record(ctx, acc)
	if err != nil {
		return PortfolioView{}, record{}, err
	}
	snap, err := s.portfolio.Latest(ctx, accountID)
	return snap, r, err
}

func (s *Ledger) Read(ctx context.Context, accountID string) (LedgerView, error) {
	snap, r, err := s.read(ctx, accountID)
	if err != nil {
		return LedgerView{}, err
	}

	l := analytics.ComputeLedger(r.rows, r.at)
	out := LedgerView{ReadAt: r.at, Truncated: r.truncated, Total: l.Total, Years: l.Years, Notices: []string{}, Fees: r.fees, Entries: make([]LedgerEntry, len(r.rows))}
	if out.Years == nil {
		out.Years = []analytics.LedgerYear{}
	}
	if r.truncated {
		out.Notices = append(out.Notices, "거래가 너무 많아 오래된 내역은 읽지 못했습니다")
	}
	if l.Unconverted > 0 {
		out.Notices = append(out.Notices, fmt.Sprintf("환율이 없는 달러 거래 %d건은 합계에서 뺐습니다", l.Unconverted))
	}
	if l.UnknownRows > 0 {
		out.Notices = append(out.Notices, fmt.Sprintf("종류를 모르는 거래 %d건은 합계에서 뺐습니다", l.UnknownRows))
	}
	out.Gain = gain(snap, r)

	names := map[classify.Key]string{}
	for _, h := range snap.Holdings {
		names[classify.KeyOf(h.Market, h.Code)] = h.Name
	}
	for i, t := range r.rows {
		e := LedgerEntry{Type: t.Type, Date: t.Date, Settled: t.Settled, Cancelled: t.Cancelled, Market: t.Market, Currency: t.Currency,
			Code: t.Code, Quantity: t.Quantity, Price: t.Price, Net: t.Net, Commission: t.Commission, Tax: t.Tax}
		k := classify.KeyOf(t.Market, t.Code)
		if e.Name = names[k]; e.Name == "" && t.Code != "" {
			e.Name = s.securities.listedName(k)
			names[k] = e.Name
		}
		if e.Name == "" {
			e.Name = t.Code
		}
		if e.Name == "" {
			e.Name = t.ISIN
		}
		out.Entries[i] = e
	}
	return out, nil
}

// gain takes only what was booked before the snapshot: a later deposit is not in its total.
func gain(snap PortfolioView, r record) Gain {
	g := Gain{AsOf: &snap.AsOf}
	l := analytics.ComputeLedger(r.rows, snap.AsOf)
	withheld := snap.Quality.CashNotices()
	if r.truncated {
		withheld = append(withheld, "오래된 내역이 빠져 넣은 돈을 모릅니다")
	}
	if l.Unconverted > 0 {
		withheld = append(withheld, "환율이 없는 달러 거래가 있어 넣은 돈을 모릅니다")
	}
	if l.HiddenAssets {
		withheld = append(withheld, "채권이나 옵션을 갖고 있는데, 토스가 보유 목록에 넣어 주지 않아 총자산을 모릅니다")
	}
	if len(withheld) > 0 {
		g.Decision = Decision{State: Withheld, Reason: strings.Join(withheld, "\n")}
		return g
	}
	estimated := snap.Quality.FxNotices()
	if l.UnpricedMoves > 0 {
		estimated = append(estimated, fmt.Sprintf("다른 곳에서 들어오거나 나간 주식 %d건은 값을 몰라 넣은 돈에 세지 않았습니다", l.UnpricedMoves))
	}
	if l.UnknownRows > 0 {
		estimated = append(estimated, "종류를 모르는 거래가 있습니다")
	}
	g.Decision = Decision{State: Allowed}
	if len(estimated) > 0 {
		g.Decision = Decision{State: Estimated, Reason: strings.Join(estimated, "\n")}
	}
	v := snap.TotalKRW.Sub(l.Total.NetPaidInKRW)
	g.TotalKRW, g.GainKRW = &snap.TotalKRW, &v
	return g
}

func (s *Ledger) record(ctx context.Context, acc domain.Account) (record, error) {
	s.mu.Lock()
	r, ok := s.last[acc.ID]
	s.mu.Unlock()
	if ok && s.now().Sub(r.at) < ledgerAge {
		return r, nil
	}
	shared := context.WithoutCancel(ctx)
	done := s.reads.DoChan(acc.ID, func() (any, error) {
		ctx, cancel := context.WithTimeout(shared, ledgerTimeout)
		defer cancel()
		at := s.now().UTC()
		rows, truncated, err := s.provider.Transactions(ctx, acc.ProviderRef)
		if err != nil {
			return record{}, err
		}
		fees, err := s.provider.Commissions(ctx, acc.ProviderRef)
		if err != nil {
			slog.WarnContext(ctx, "no commission rates", "err", err)
			fees = nil
		}
		r := record{rows, truncated, append([]domain.Commission{}, fees...), at}
		s.mu.Lock()
		s.last[acc.ID] = r
		s.mu.Unlock()
		return r, nil
	})
	select {
	case <-ctx.Done():
		return record{}, ctx.Err()
	case r := <-done:
		return r.Val.(record), r.Err
	}
}
