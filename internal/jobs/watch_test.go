package jobs

import (
	"context"
	"errors"
	"io"
	"log/slog"
	"path/filepath"
	"testing"
	"testing/synctest"
	"time"

	"github.com/shopspring/decimal"

	"github.com/1ncarnati0n/PBai_backEnd/internal/app"
	"github.com/1ncarnati0n/PBai_backEnd/internal/domain"
	"github.com/1ncarnati0n/PBai_backEnd/internal/marketdata/mock"
	"github.com/1ncarnati0n/PBai_backEnd/internal/storage/sqlite"
)

// crashing gives the holdings another worth each Korean day; "" fails to answer.
type crashing struct {
	*mock.Provider
	start time.Time
	worth []string
}

func (c *crashing) Read(ctx context.Context, ref string) (domain.Snapshot, error) {
	w := c.worth[min(len(c.worth)-1, int(time.Since(c.start).Hours()/24))]
	if w == "" {
		return domain.Snapshot{}, errors.New("down")
	}
	s, err := c.Provider.Read(ctx, ref)
	for i := range s.Holdings {
		s.Holdings[i].Evaluation = s.Holdings[i].Evaluation.Mul(decimal.RequireFromString(w))
	}
	return s, err
}

// The whole server but HTTP, on a virtual clock: a crash over ten days of
// daily records, with nobody opening the app, is told once.
func TestACrashIsToldOnce(t *testing.T) {
	path := filepath.Join(t.TempDir(), "t.db")
	synctest.Test(t, func(t *testing.T) {
		log := slog.New(slog.NewTextHandler(io.Discard, nil))
		ctx, cancel := context.WithCancel(t.Context())
		db, _, err := sqlite.Open(ctx, path)
		if err != nil {
			t.Fatal(err)
		}
		store, err := sqlite.NewStore(ctx, db, "mock")
		if err != nil {
			t.Fatal(err)
		}
		m := &crashing{Provider: mock.New(), start: time.Now(), worth: []string{"1", "1", "0.9", "0.8", "0.6", "0.55", "", "0.6", "0.65", "0.7"}}
		port := app.NewPortfolio(m, store)
		if err := port.RegisterAccounts(ctx); err != nil {
			t.Fatal(err)
		}
		principles := app.NewPrinciples(store, port)
		alerts := app.NewAlerts(store, port, app.NewTargets(store, port, principles), principles,
			app.NewRisk(app.NewLedger(m, port, app.NewSecurities(m, m, store))))
		daily, err := NewDailyCapture(port, 10, 0, log)
		if err != nil {
			t.Fatal(err)
		}
		watch := NewWatch(port, alerts, log)
		daily.Done = watch.Captured
		done := make(chan struct{}, 2)
		go func() { watch.Run(ctx); done <- struct{}{} }()
		go func() { daily.Run(ctx); done <- struct{}{} }()

		time.Sleep(10 * 24 * time.Hour)
		synctest.Wait()
		v, err := alerts.List(ctx)
		if err != nil {
			t.Fatal(err)
		}
		falls, failures := 0, 0
		for _, a := range v.Alerts {
			switch a.Kind {
			case domain.AlertDrawdown:
				falls++
				// Told on the fourth day, when the account was first 10% down.
				if day := int(a.OpenedAt.Sub(m.start).Hours() / 24); day != 3 || a.ClosedAt != nil {
					t.Errorf("told on day %d, closed %v: %s", day, a.ClosedAt, a.Message)
				}
			case domain.AlertCapture:
				failures++
				if a.ClosedAt == nil {
					t.Errorf("the next day's record did not end %s", a.Message)
				}
			}
		}
		if falls != 1 || failures != 1 {
			t.Errorf("%d alerts of the fall and %d of the failed record: %+v", falls, failures, v.Alerts)
		}
		cancel()
		<-done
		<-done
		db.Close()
	})
}
