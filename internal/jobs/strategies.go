package jobs

import (
	"context"
	"log/slog"
	"time"
)

// StrategyKeeper is the part of app.Strategies the job uses.
type StrategyKeeper interface {
	Advance(ctx context.Context) error
}

// strategyPoll is how often paper runs look for a new trading day. A look
// without one costs no download.
const strategyPoll = time.Hour

// KeepStrategies records the paper runs of strategies until ctx ends.
func KeepStrategies(ctx context.Context, k StrategyKeeper, log *slog.Logger) {
	for {
		if err := k.Advance(ctx); err != nil && ctx.Err() == nil {
			log.Warn("paper runs not fully recorded; trying again in an hour", "err", err)
		}
		select {
		case <-ctx.Done():
			return
		case <-time.After(strategyPoll):
		}
	}
}
