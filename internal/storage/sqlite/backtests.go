package sqlite

import (
	"context"
	"encoding/json"
	"fmt"
	"strconv"
	"strings"
	"time"

	"github.com/1ncarnati0n/PBai_backEnd/internal/domain"
	"github.com/1ncarnati0n/PBai_backEnd/internal/storage/sqlite/dbgen"
)

// AddHistorySets stores all of them or none.
func (s *Store) AddHistorySets(ctx context.Context, sets []domain.HistorySet) error {
	tx, err := s.db.BeginTx(ctx, nil)
	if err != nil {
		return err
	}
	defer tx.Rollback()
	q := s.q.WithTx(tx)
	for _, h := range sets {
		var b strings.Builder
		for _, p := range h.Points {
			b.WriteString(p.Date + "," + strconv.FormatFloat(p.Value, 'g', -1, 64) + "\n")
		}
		if err := q.InsertHistorySet(ctx, dbgen.InsertHistorySetParams{
			ID: h.ID, Key: string(h.Key), Provider: h.Provider, Source: h.Source, CapturedAt: formatTime(h.CapturedAt), Points: b.String(),
		}); err != nil {
			return err
		}
	}
	return tx.Commit()
}

func (s *Store) LatestHistorySet(ctx context.Context, key domain.HistoryKey) (domain.HistorySet, error) {
	r, err := s.q.LatestHistorySet(ctx, string(key))
	if err != nil {
		return domain.HistorySet{}, notFound(err)
	}
	h := domain.HistorySet{ID: r.ID, Key: key, Provider: r.Provider, Source: r.Source}
	if h.CapturedAt, err = time.Parse(timeLayout, r.CapturedAt); err != nil {
		return h, err
	}
	for line := range strings.Lines(r.Points) {
		date, value, _ := strings.Cut(strings.TrimSpace(line), ",")
		v, err := strconv.ParseFloat(value, 64)
		if err != nil {
			return h, fmt.Errorf("history %s: %w", r.ID, err)
		}
		h.Points = append(h.Points, domain.HistoryPoint{Date: date, Value: v})
	}
	return h, nil
}

func (s *Store) AddBacktest(ctx context.Context, b domain.Backtest) error {
	sets, err := json.Marshal(b.Sets)
	if err != nil {
		return err
	}
	return s.q.InsertBacktest(ctx, dbgen.InsertBacktestParams{
		ID: b.ID, CreatedAt: formatTime(b.CreatedAt), Engine: int64(b.Engine), Spec: b.Spec, Sets: string(sets), Result: b.Result,
	})
}

func (s *Store) Backtest(ctx context.Context, id string) (domain.Backtest, error) {
	r, err := s.q.GetBacktest(ctx, id)
	if err != nil {
		return domain.Backtest{}, notFound(err)
	}
	return backtest(r)
}

// Backtests lists the newest first.
func (s *Store) Backtests(ctx context.Context, limit int) ([]domain.Backtest, error) {
	rows, err := s.q.ListBacktests(ctx, int64(limit))
	if err != nil {
		return nil, err
	}
	out := make([]domain.Backtest, len(rows))
	for i, r := range rows {
		if out[i], err = backtest(r); err != nil {
			return nil, err
		}
	}
	return out, nil
}

// BacktestTries counts the different specs ever run.
func (s *Store) BacktestTries(ctx context.Context) (int, error) {
	n, err := s.q.CountBacktestSpecs(ctx)
	return int(n), err
}

func backtest(r dbgen.Backtest) (domain.Backtest, error) {
	b := domain.Backtest{ID: r.ID, Engine: int(r.Engine), Spec: r.Spec, Result: r.Result}
	var err error
	if b.CreatedAt, err = time.Parse(timeLayout, r.CreatedAt); err != nil {
		return b, err
	}
	return b, json.Unmarshal([]byte(r.Sets), &b.Sets)
}
