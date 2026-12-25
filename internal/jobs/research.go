package jobs

import (
	"context"
	"log/slog"
	"time"
)

// PaperKeeper is the part of app.Research the job uses.
type PaperKeeper interface {
	Advance(ctx context.Context) error
}

// KeepResearch gathers new papers until ctx ends. The service decides when it
// is time; the agent, which costs money, is never called from here.
func KeepResearch(ctx context.Context, k PaperKeeper, log *slog.Logger) {
	for {
		if err := k.Advance(ctx); err != nil && ctx.Err() == nil {
			log.Warn("could not look for new papers", "err", err)
		}
		select {
		case <-ctx.Done():
			return
		case <-time.After(time.Hour):
		}
	}
}
