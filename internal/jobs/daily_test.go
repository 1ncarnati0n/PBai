package jobs

import (
	"context"
	"errors"
	"io"
	"log/slog"
	"sync"
	"testing"
	"testing/synctest"
	"time"

	"github.com/1ncarnati0n/PBai_backEnd/internal/app"
	"github.com/1ncarnati0n/PBai_backEnd/internal/domain"
)

// fake keeps the capture times of one account. outcomes are used up one per
// capture: an error, "incomplete", or nil for a complete snapshot.
type fake struct {
	mu       sync.Mutex
	captures []time.Time
	latest   *app.PortfolioView
	outcomes []any
	none     bool
}

func (f *fake) Accounts(context.Context) ([]domain.Account, error) {
	if f.none {
		return nil, nil
	}
	return []domain.Account{{ID: "a"}}, nil
}

func (f *fake) count() int {
	f.mu.Lock()
	defer f.mu.Unlock()
	return len(f.captures)
}

func (f *fake) Latest(context.Context, string) (app.PortfolioView, error) {
	f.mu.Lock()
	defer f.mu.Unlock()
	if f.latest == nil {
		return app.PortfolioView{}, app.ErrNotFound
	}
	return *f.latest, nil
}

func (f *fake) Capture(context.Context, string) (app.PortfolioView, error) {
	f.mu.Lock()
	defer f.mu.Unlock()
	f.captures = append(f.captures, time.Now())
	var outcome any
	if len(f.outcomes) > 0 {
		outcome, f.outcomes = f.outcomes[0], f.outcomes[1:]
	}
	if err, failed := outcome.(error); failed {
		return app.PortfolioView{}, err
	}
	v := view(time.Now(), outcome == nil)
	f.latest = &v
	return v, nil
}

func view(at time.Time, complete bool) app.PortfolioView {
	v := app.PortfolioView{}
	v.AsOf = at
	v.Gates.PeriodChange = app.Decision{State: app.Allowed}
	if !complete {
		v.Gates.PeriodChange = app.Decision{State: app.Withheld, Reason: "USD 현금 빠짐"}
	}
	return v
}

// The synctest clock starts at 2000-01-01 09:00 in Korea.
func start(t *testing.T, f *fake, hour int, test func(j *DailyCapture)) {
	t.Helper()
	synctest.Test(t, func(t *testing.T) {
		j, err := NewDailyCapture(f, hour, 0, slog.New(slog.NewTextHandler(io.Discard, nil)))
		if err != nil {
			t.Fatal(err)
		}
		ctx, cancel := context.WithCancel(t.Context())
		done := make(chan struct{})
		go func() { j.Run(ctx); close(done) }()
		synctest.Wait()
		test(j)
		cancel()
		<-done // Run returns when the server stops
	})
}

func TestDailyCaptureKeepsItsTime(t *testing.T) {
	f := &fake{}
	start(t, f, 10, func(j *DailyCapture) {
		if f.count() != 0 {
			t.Fatalf("captured before its time: %v", f.captures)
		}
		if s := j.Status(); !s.Enabled || s.At != "10:00" || s.Last != nil || s.Next.Sub(time.Now()) != time.Hour {
			t.Errorf("status = %+v", s)
		}
		time.Sleep(3 * 24 * time.Hour)
		synctest.Wait()
		if f.count() != 3 {
			t.Fatalf("captures = %v", f.captures)
		}
		f.mu.Lock()
		defer f.mu.Unlock()
		for i, at := range f.captures {
			if want := time.Date(2000, 1, 1+i, 1, 0, 0, 0, time.UTC); !at.Equal(want) {
				t.Errorf("capture %d at %s, want %s", i, at, want)
			}
		}
		if s := j.Status(); s.Last == nil || s.Last.State != "ok" || s.Last.Attempts != 1 {
			t.Errorf("status = %+v", s.Last)
		}
	})
}

func TestDailyCaptureMakesUpOnlyToday(t *testing.T) {
	at := func(hour int) time.Time { return time.Date(2000, 1, 1, hour, 0, 0, 0, time.UTC) } // Korea is 9 hours ahead
	for name, c := range map[string]struct {
		latest *app.PortfolioView
		want   int
	}{
		"nothing stored":            {nil, 1},
		"recorded before the time":  {new(view(at(-2), true)), 1},
		"refreshed after the time":  {new(view(at(-1).Add(time.Minute), true)), 0},
		"incomplete after the time": {new(view(at(-1).Add(time.Minute), false)), 1},
	} {
		f := &fake{latest: c.latest}
		start(t, f, 8, func(*DailyCapture) { // an hour late
			if f.count() != c.want {
				t.Errorf("%s: captures = %v", name, f.captures)
			}
		})
	}
	// Started before today's time: yesterday's stays empty.
	f := &fake{}
	start(t, f, 23, func(*DailyCapture) {
		if f.count() != 0 {
			t.Errorf("made up for yesterday: %v", f.captures)
		}
	})
}

func TestDailyCaptureRetriesThenGivesUpForTheDay(t *testing.T) {
	down := errors.Join(app.ErrUpstream, errors.New("account 12345678 refused"))
	f := &fake{outcomes: []any{down, "incomplete", nil, down, down, down, nil}}
	start(t, f, 10, func(j *DailyCapture) {
		time.Sleep(time.Hour + 5*time.Minute)
		synctest.Wait()
		if s := j.Status().Last; f.count() != 1 || s.State != "failed" || s.Detail != app.ErrUpstream.Error() {
			t.Fatalf("first attempt: %v %+v", f.captures, s)
		}
		time.Sleep(10 * time.Minute)
		synctest.Wait()
		if s := j.Status().Last; s.State != "incomplete" || s.Detail != "USD 현금 빠짐" {
			t.Errorf("second attempt: %+v", s)
		}
		time.Sleep(10 * time.Minute)
		synctest.Wait()
		if s := j.Status().Last; f.count() != 3 || s.State != "ok" || s.Attempts != 3 {
			t.Errorf("third attempt: %v %+v", f.captures, s)
		}
		// The next day fails three times and stops; the day after starts again.
		time.Sleep(24 * time.Hour)
		synctest.Wait()
		if s := j.Status().Last; f.count() != 6 || s.State != "failed" || s.Attempts != 3 {
			t.Errorf("gave up: %v %+v", f.captures, s)
		}
		time.Sleep(24 * time.Hour)
		synctest.Wait()
		if s := j.Status().Last; f.count() != 7 || s.State != "ok" {
			t.Errorf("day after: %v %+v", f.captures, s)
		}
	})
	none := &fake{none: true}
	start(t, none, 8, func(j *DailyCapture) {
		if s := j.Status().Last; s == nil || s.State != "failed" || s.Detail != app.ErrUnavailable.Error() {
			t.Errorf("no account: %+v", s)
		}
	})
}
