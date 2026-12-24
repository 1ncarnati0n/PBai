package app

import (
	"context"
	"errors"
	"fmt"
	"strings"
	"time"

	"github.com/shopspring/decimal"

	"github.com/1ncarnati0n/PBai_backEnd/internal/analytics"
	"github.com/1ncarnati0n/PBai_backEnd/internal/classify"
	"github.com/1ncarnati0n/PBai_backEnd/internal/domain"
)

// ReturnsView is what the money put in has earned since the first deposit.
type ReturnsView struct {
	AsOf         time.Time        `json:"asOf" doc:"The snapshot whose total was used"`
	Since        string           `json:"since" doc:"Korean day of the first deposit; empty when withheld"`
	Days         int              `json:"days"`
	Decision     Decision         `json:"decision" doc:"withheld: every figure is absent"`
	NetPaidInKRW *decimal.Decimal `json:"netPaidInKrw" nullable:"true"`
	TotalKRW     *decimal.Decimal `json:"totalKrw" nullable:"true"`
	GainKRW      *decimal.Decimal `json:"gainKrw" nullable:"true"`
	// Return is after costs and taxes paid and with dividends, as they are all in the total.
	Return    *analytics.MoneyReturn `json:"return,omitempty"`
	Benchmark *Benchmark             `json:"benchmark,omitempty" doc:"Absent unless asked for"`
}

// Benchmark is the same money put into one Korean-listed fund on the same days.
type Benchmark struct {
	Market   domain.Market          `json:"market" enum:"KR,US"`
	Code     string                 `json:"code"`
	Name     string                 `json:"name"`
	State    string                 `json:"state" enum:"compared,needs_bars,withheld" doc:"needs_bars: capture the security's bars and ask again"`
	Reason   string                 `json:"reason" doc:"Empty when compared"`
	Through  string                 `json:"through" doc:"Day of the last close used; empty unless compared"`
	ValueKRW *decimal.Decimal       `json:"valueKrw" nullable:"true" doc:"Price only: no dividends, costs or taxes"`
	AheadKRW *decimal.Decimal       `json:"aheadKrw" nullable:"true" doc:"The account's total less valueKrw"`
	Return   *analytics.MoneyReturn `json:"return,omitempty"`
}

// RestView takes apart the rest of a change between two snapshots.
type RestView struct {
	Decision Decision             `json:"decision" doc:"withheld: split is absent"`
	Split    *analytics.RestSplit `json:"split,omitempty"`
}

// Returns measures the account against the money put into it. It reads the
// provider's record through Ledger and stores nothing.
type Returns struct {
	ledger *Ledger
	bars   BarStore
}

func NewReturns(l *Ledger, b BarStore) *Returns { return &Returns{ledger: l, bars: b} }

// Since measures from the first deposit. benchmark is a Korean code, or empty.
func (s *Returns) Since(ctx context.Context, accountID, benchmark string) (ReturnsView, error) {
	snap, r, err := s.ledger.read(ctx, accountID)
	if err != nil {
		return ReturnsView{}, err
	}
	zone, err := domain.MarketKR.Zone()
	if err != nil {
		return ReturnsView{}, err
	}
	g := gain(snap, r)
	v := ReturnsView{AsOf: snap.AsOf, Decision: g.Decision}
	withhold := func(reason string) (ReturnsView, error) {
		v.Decision = Decision{State: Withheld, Reason: reason}
		return v, nil
	}
	if g.Decision.State == Withheld {
		return v, nil
	}
	// A gain missing one transfer is off by its value; a rate is off by any factor.
	if analytics.ComputeLedger(r.rows, snap.AsOf).UnpricedMoves > 0 {
		return withhold("다른 곳에서 들어오거나 나간 주식의 값을 몰라 수익률을 계산할 수 없습니다")
	}
	flows := analytics.Flows(r.rows, snap.AsOf, zone)
	if len(flows) == 0 {
		return withhold("입금 내역이 없습니다")
	}
	today := snap.AsOf.In(zone).Format(time.DateOnly)
	end, err := time.Parse(time.DateOnly, today)
	if err != nil {
		return v, err
	}
	ret, ok := analytics.ComputeMoneyReturn(flows, snap.TotalKRW, end)
	if !ok {
		return withhold("첫 입금 뒤 하루가 지나지 않았거나, 입출금이 섞여 수익률이 하나로 정해지지 않습니다")
	}
	v.Since, v.Days = flows[0].Day.Format(time.DateOnly), int(end.Sub(flows[0].Day).Hours()/24)
	paid := snap.TotalKRW.Sub(*g.GainKRW)
	v.NetPaidInKRW, v.TotalKRW, v.GainKRW, v.Return = &paid, &snap.TotalKRW, g.GainKRW, &ret
	if benchmark == "" {
		return v, nil
	}
	b, err := s.replay(ctx, classify.KeyOf(domain.MarketKR, benchmark), flows, snap.TotalKRW, today, end, zone)
	v.Benchmark = &b
	return v, err
}

func (s *Returns) replay(ctx context.Context, k classify.Key, flows []analytics.Flow, total decimal.Decimal, today string, end time.Time, zone *time.Location) (Benchmark, error) {
	b := Benchmark{Market: k.Market, Code: k.Code, Name: s.ledger.securities.listedName(k), State: "needs_bars", Reason: "이 종목의 일봉을 아직 받지 않았습니다"}
	if b.Name == "" {
		b.Name = k.Code
	}
	set, err := s.bars.LatestBarSet(ctx, k.Market, k.Code)
	if errors.Is(err, ErrNotFound) || err == nil && len(set.Bars) == 0 {
		return b, nil
	}
	if err != nil {
		return b, err
	}
	// Bars from before the snapshot's day would set an old price against a new total.
	if set.CapturedAt.In(zone).Format(time.DateOnly) < today {
		b.Reason = "받아 둔 일봉이 총평가를 읽은 날보다 오래됐습니다"
		return b, nil
	}
	closes := make([]analytics.Close, len(set.Bars))
	for i, x := range set.Bars {
		closes[i] = analytics.Close{Date: x.Date, Price: x.Close}
		if x.Date <= today {
			b.Through = x.Date
		}
	}
	b.State, b.Reason = "withheld", ""
	if first := flows[0].Day.Format(time.DateOnly); closes[0].Date > first {
		b.Through, b.Reason = "", fmt.Sprintf("이 종목의 일봉이 %s부터라 첫 입금일(%s)을 덮지 못합니다", closes[0].Date, first)
		return b, nil
	}
	value, ok := analytics.Replay(flows, closes, today)
	if !ok {
		b.Through, b.Reason = "", "이 종목에 넣었다면 중간에 뺄 돈이 모자랍니다"
		return b, nil
	}
	ahead := total.Sub(value)
	b.State, b.ValueKRW, b.AheadKRW = "compared", &value, &ahead
	if ret, ok := analytics.ComputeMoneyReturn(flows, value, end); ok {
		b.Return = &ret
	}
	return b, nil
}

// Rest splits what Portfolio.Change left over, over the same two snapshots.
func (s *Returns) Rest(ctx context.Context, id, fromID string) (RestView, error) {
	c, err := s.ledger.portfolio.Change(ctx, id, fromID)
	if err != nil {
		return RestView{}, err
	}
	if c.Change == nil {
		reason := c.Reason
		if reason == "" {
			reason = "비교할 기록이 없습니다"
		}
		return RestView{Decision: Decision{State: Withheld, Reason: reason}}, nil
	}
	snap, err := s.ledger.portfolio.Snapshot(ctx, id, nil)
	if err != nil {
		return RestView{}, err
	}
	_, r, err := s.ledger.read(ctx, snap.AccountID)
	if err != nil {
		return RestView{}, err
	}
	split, unconverted, unknown := analytics.SplitRest(r.rows, c.From.CapturedAt, c.To.CapturedAt, c.Change.OtherKRW)
	var missing []string
	if unconverted > 0 {
		missing = append(missing, fmt.Sprintf("이 기간에 환율이 없는 달러 거래가 %d건 있습니다", unconverted))
	}
	if r.truncated && !covers(r.rows, c.From.CapturedAt) {
		missing = append(missing, "거래가 너무 많아 이 기간의 내역을 다 읽지 못했습니다")
	}
	if len(missing) > 0 {
		return RestView{Decision: Decision{State: Withheld, Reason: strings.Join(missing, "\n")}}, nil
	}
	v := RestView{Decision: Decision{State: Allowed}, Split: &split}
	if unknown > 0 {
		v.Decision = Decision{State: Estimated, Reason: fmt.Sprintf("종류나 값을 모르는 거래(주식 입고 · 출고 포함) %d건은 남은 금액에 들어 있습니다", unknown)}
	}
	return v, nil
}

// covers: a truncated record still reaches back to at or earlier.
func covers(rows []domain.Transaction, at time.Time) bool {
	for _, t := range rows {
		if t.At != nil && !t.At.After(at) {
			return true
		}
	}
	return false
}
