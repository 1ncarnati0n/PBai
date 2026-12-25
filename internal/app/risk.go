package app

import (
	"context"
	"fmt"
	"time"

	"github.com/shopspring/decimal"

	"github.com/1ncarnati0n/PBai_backEnd/internal/analytics"
)

// RiskView is how far the account has fallen and how much it moves, over the
// days PBai has on record.
type RiskView struct {
	AsOf     *time.Time      `json:"asOf,omitempty" doc:"The last record used"`
	Since    string          `json:"since" doc:"Korean day of the first record; empty without one"`
	Records  int             `json:"records" doc:"Days on record, one each"`
	Decision Decision        `json:"decision" doc:"withheld: risk is absent"`
	Risk     *analytics.Risk `json:"risk,omitempty"`
}

// Risk reads the stored days and the provider's record of deposits.
type Risk struct{ ledger *Ledger }

func NewRisk(l *Ledger) *Risk { return &Risk{ledger: l} }

func (s *Risk) Get(ctx context.Context, accountID string) (RiskView, error) {
	port := s.ledger.portfolio
	if _, err := port.store.Account(ctx, accountID); err != nil {
		return RiskView{}, err
	}
	chosen, _, _, err := port.days(ctx, accountID)
	if err != nil {
		return RiskView{}, err
	}
	v := RiskView{Records: len(chosen)}
	withhold := func(reason string) (RiskView, error) {
		v.Decision = Decision{State: Withheld, Reason: reason}
		return v, nil
	}
	if len(chosen) > 0 {
		v.Since, v.AsOf = chosen[0].CapturedAt.In(korea).Format(time.DateOnly), &chosen[len(chosen)-1].CapturedAt
	}
	if len(chosen) < 2 {
		return withhold("온전한 기록이 이틀 치 이상 쌓이면 계산합니다")
	}
	points := make([]analytics.Valued, len(chosen))
	for i, x := range chosen {
		snap, err := port.store.Snapshot(ctx, x.ID)
		if err != nil {
			return RiskView{}, err
		}
		p, err := port.view(ctx, snap, nil)
		if err != nil {
			return RiskView{}, err
		}
		points[i] = analytics.Valued{At: snap.CapturedAt, Date: snap.CapturedAt.In(korea).Format(time.DateOnly), KRW: p.TotalKRW}
	}
	first, last := points[0].At, points[len(points)-1].At

	_, r, err := s.ledger.read(ctx, accountID)
	if err != nil {
		return RiskView{}, err
	}
	_, unconverted, unknown := analytics.SplitRest(r.rows, first, last, decimal.Zero)
	switch {
	case unconverted > 0:
		return withhold(fmt.Sprintf("이 기간에 환율이 없는 달러 거래가 %d건 있어 넣고 뺀 돈을 모릅니다", unconverted))
	case r.truncated && !covers(r.rows, first):
		return withhold("거래가 너무 많아 이 기간의 입출금을 다 읽지 못했습니다")
	case analytics.ComputeLedger(r.rows, last).HiddenAssets:
		return withhold("채권이나 옵션을 갖고 있는데, 토스가 보유 목록에 넣어 주지 않아 총자산을 모릅니다")
	}
	risk, ok := analytics.ComputeRisk(points, analytics.Flows(r.rows, last, korea))
	if !ok {
		return withhold("입출금이 기록된 총평가와 맞지 않아 계산할 수 없습니다")
	}
	v.Risk, v.Decision = &risk, Decision{State: Allowed}
	if unknown > 0 {
		v.Decision = Decision{State: Estimated, Reason: fmt.Sprintf("종류나 값을 모르는 거래(주식 입고 · 출고 포함)가 %d건 있어, 그만큼 오르내린 것으로 보일 수 있습니다", unknown)}
	}
	return v, nil
}
