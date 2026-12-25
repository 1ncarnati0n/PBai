package app

import (
	"context"
	"errors"
	"fmt"
	"time"

	"github.com/google/uuid"
	"github.com/shopspring/decimal"

	"github.com/1ncarnati0n/PBai_backEnd/internal/domain"
)

const (
	// coolingWait has no research behind the number: a week is long enough for
	// a first reaction to pass.
	coolingWait = 7 * 24 * time.Hour
	// coolingValid: a request from an earlier fall does not open the door later.
	coolingValid = 30 * 24 * time.Hour
)

// ErrCooling: the account is falling, and a change that adds risk has to wait.
var ErrCooling = errors.New("기다려야 합니다")

type CoolingStore interface {
	OpenAlerts(ctx context.Context) ([]domain.Alert, error)
	AddRiskRequest(ctx context.Context, r domain.RiskRequest) error
	RiskRequests(ctx context.Context, subject string) ([]domain.RiskRequest, error)
}

// cool holds back a change that adds risk while a drawdown alert is open. The
// first try is noted; asked again after the wait, for no more risk than was
// noted, it goes through. level is nil when the risk could not be computed.
func cool(ctx context.Context, s CoolingStore, now time.Time, subject string, level *decimal.Decimal) error {
	open, err := s.OpenAlerts(ctx)
	if err != nil {
		return err
	}
	falling := false
	for _, a := range open {
		falling = falling || a.Kind == domain.AlertDrawdown
	}
	if !falling {
		return nil
	}
	asked, err := s.RiskRequests(ctx, subject)
	if err != nil {
		return err
	}
	var since *time.Time
	for _, r := range asked { // oldest first
		enough := level == nil && r.Level == nil || level != nil && r.Level != nil && !level.GreaterThan(*r.Level)
		if enough && now.Sub(r.RequestedAt) < coolingValid {
			since = &r.RequestedAt
			break
		}
	}
	if since == nil {
		since = &now
		if err := s.AddRiskRequest(ctx, domain.RiskRequest{ID: uuid.Must(uuid.NewV7()).String(), Subject: subject, Level: level, RequestedAt: now.UTC()}); err != nil {
			return err
		}
	}
	if ready := since.Add(coolingWait); now.Before(ready) {
		return fmt.Errorf("%w: 계좌가 크게 내린 동안에는 위험을 늘리는 변경을 %d일 뒤에 저장합니다. 요청을 적어 두었으니 %s 뒤에 같은 내용으로 다시 저장하세요. 위험을 줄이는 변경은 바로 저장됩니다",
			ErrCooling, int(coolingWait.Hours()/24), ready.In(korea).Format("2006-01-02 15:04"))
	}
	return nil
}
