package marketdata

import (
	"context"
	"errors"
	"fmt"
	"math"
	"time"

	"github.com/1ncarnati0n/PBai_backEnd/internal/domain"
)

// ErrHistory is shown to the user; wrap it with detail for the log.
var ErrHistory = errors.New("과거 자료를 내려받지 못했습니다. 잠시 뒤 다시 시도하세요")

// HistoryReader downloads decades of market history. It fills Key, Provider,
// Source and Points of one set per domain.HistoryKeys; the app stamps the rest.
type HistoryReader interface {
	History(ctx context.Context) ([]domain.HistorySet, error)
}

// What a value of each series can be, in its own unit. A changed file layout
// usually lands outside.
var historyRange = map[domain.HistoryKey][2]float64{
	domain.HistoryUSExcess:   {-30, 30},
	domain.HistoryExUSExcess: {-30, 30},
	domain.HistoryBill:       {-1, 3},
	domain.HistoryUS10Y:      {0, 25},
	domain.HistoryUSDKRW:     {500, 5000},
}

// CheckHistory rejects a series a backtest could not trust.
func CheckHistory(s domain.HistorySet) error {
	limits, known := historyRange[s.Key]
	if !known || len(s.Points) < 100 {
		return fmt.Errorf("%w: %s has %d points", ErrHistory, s.Key, len(s.Points))
	}
	prev := ""
	for _, p := range s.Points {
		if _, err := time.Parse(time.DateOnly, p.Date); err != nil || p.Date <= prev {
			return fmt.Errorf("%w: %s date %q after %q", ErrHistory, s.Key, p.Date, prev)
		}
		if math.IsNaN(p.Value) || p.Value < limits[0] || p.Value > limits[1] {
			return fmt.Errorf("%w: %s is %v on %s", ErrHistory, s.Key, p.Value, p.Date)
		}
		prev = p.Date
	}
	return nil
}
