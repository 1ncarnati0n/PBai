package jobs

import (
	"context"
	"errors"
	"log/slog"
	"time"

	"github.com/1ncarnati0n/PBai_backEnd/internal/app"
	"github.com/1ncarnati0n/PBai_backEnd/internal/domain"
)

// Checker is the part of app.Alerts the job uses.
type Checker interface {
	Check(ctx context.Context, accountID string) error
	Captured(ctx context.Context, run app.CaptureRun) error
}

type accountList interface {
	Accounts(ctx context.Context) ([]domain.Account, error)
}

// Watch checks the user's rules after every record and every change of the
// rules, one check at a time. It only reads the account.
type Watch struct {
	accounts accountList
	checker  Checker
	log      *slog.Logger
	asked    chan struct{}
}

func NewWatch(a accountList, c Checker, log *slog.Logger) *Watch {
	return &Watch{accounts: a, checker: c, log: log, asked: make(chan struct{}, 1)}
}

// Recheck asks for a check soon. It never blocks; asks that pile up become one.
func (w *Watch) Recheck() {
	select {
	case w.asked <- struct{}{}:
	default:
	}
}

// Captured is for DailyCapture.Done.
func (w *Watch) Captured(ctx context.Context, run app.CaptureRun) {
	if err := w.checker.Captured(ctx, run); err != nil {
		w.log.Error("could not note how the daily capture went", "err", err)
	}
	w.Recheck()
}

// Run checks once at the start, then whenever asked, until ctx ends. A check
// that failed, as when the broker does not answer, is tried again.
func (w *Watch) Run(ctx context.Context) {
	for n := 1; ; {
		err := w.check(ctx)
		if ctx.Err() != nil {
			return
		}
		var retry <-chan time.Time
		if err != nil {
			w.log.Warn("alerts not fully checked", "attempt", n, "of", attempts, "err", err)
			if n < attempts {
				retry = time.After(retryWait)
			}
		}
		select {
		case <-ctx.Done():
			return
		case <-w.asked:
			n = 1
		case <-retry:
			n++
		}
	}
}

func (w *Watch) check(ctx context.Context) error {
	accounts, err := w.accounts.Accounts(ctx)
	if err != nil {
		return err
	}
	var errs []error
	for _, a := range accounts {
		if err := w.checker.Check(ctx, a.ID); !errors.Is(err, app.ErrNotFound) { // nothing recorded yet
			errs = append(errs, err)
		}
	}
	return errors.Join(errs...)
}
