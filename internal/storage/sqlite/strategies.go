package sqlite

import (
	"context"
	"encoding/json"
	"fmt"
	"time"

	"github.com/1ncarnati0n/PBai_backEnd/internal/domain"
	"github.com/1ncarnati0n/PBai_backEnd/internal/storage/sqlite/dbgen"
)

// strategyRecord is the record column.
type strategyRecord struct {
	Card        domain.StrategyCard `json:"card"`
	Instruments []domain.Instrument `json:"instruments"`
	TriedBefore bool                `json:"triedBefore"`
	Tries       int                 `json:"tries"`
}

func (s *Store) AddStrategy(ctx context.Context, x domain.Strategy) error {
	text, err := json.Marshal(strategyRecord{x.Card, x.Instruments, x.TriedBefore, x.Tries})
	if err != nil {
		return err
	}
	return s.q.InsertStrategy(ctx, dbgen.InsertStrategyParams{ID: x.ID, CreatedAt: formatTime(x.CreatedAt), Record: string(text)})
}

// Strategies lists the newest first.
func (s *Store) Strategies(ctx context.Context) ([]domain.Strategy, error) {
	rows, err := s.q.ListStrategies(ctx)
	if err != nil {
		return nil, err
	}
	out := make([]domain.Strategy, len(rows))
	for i, r := range rows {
		var rec strategyRecord
		if err := json.Unmarshal([]byte(r.Record), &rec); err != nil {
			return nil, fmt.Errorf("strategy %s: %w", r.ID, err)
		}
		at, err := time.Parse(timeLayout, r.CreatedAt)
		if err != nil {
			return nil, err
		}
		out[i] = domain.Strategy{ID: r.ID, CreatedAt: at, Card: rec.Card, Instruments: rec.Instruments, TriedBefore: rec.TriedBefore, Tries: rec.Tries}
	}
	return out, nil
}

// StrategyEvents lists those of every strategy, oldest first.
func (s *Store) StrategyEvents(ctx context.Context) ([]domain.StrategyEvent, error) {
	rows, err := s.q.ListStrategyEvents(ctx)
	if err != nil {
		return nil, err
	}
	out := make([]domain.StrategyEvent, len(rows))
	for i, r := range rows {
		at, err := time.Parse(timeLayout, r.At)
		if err != nil {
			return nil, err
		}
		out[i] = domain.StrategyEvent{ID: r.ID, StrategyID: r.StrategyID, At: at, Kind: domain.StrategyEventKind(r.Kind), Body: r.Body}
	}
	return out, nil
}

func (s *Store) PaperDays(ctx context.Context, strategyID string) ([]domain.PaperDay, error) {
	rows, err := s.q.ListPaperDays(ctx, strategyID)
	if err != nil {
		return nil, err
	}
	out := make([]domain.PaperDay, len(rows))
	for i, r := range rows {
		out[i] = domain.PaperDay{StrategyID: r.StrategyID, Date: r.Date, Value: r.Value}
		if out[i].RecordedAt, err = time.Parse(timeLayout, r.RecordedAt); err != nil {
			return nil, err
		}
		if err := json.Unmarshal([]byte(r.Levels), &out[i].Levels); err != nil {
			return nil, fmt.Errorf("paper day %s %s: %w", r.StrategyID, r.Date, err)
		}
	}
	return out, nil
}

// AddStrategyRecords stores all of them or none.
func (s *Store) AddStrategyRecords(ctx context.Context, events []domain.StrategyEvent, days []domain.PaperDay) error {
	tx, err := s.db.BeginTx(ctx, nil)
	if err != nil {
		return err
	}
	defer tx.Rollback()
	q := s.q.WithTx(tx)
	for _, e := range events {
		if err := q.InsertStrategyEvent(ctx, dbgen.InsertStrategyEventParams{ID: e.ID, StrategyID: e.StrategyID, At: formatTime(e.At), Kind: string(e.Kind), Body: e.Body}); err != nil {
			return err
		}
	}
	for _, d := range days {
		text, err := json.Marshal(d.Levels)
		if err != nil {
			return err
		}
		if err := q.InsertPaperDay(ctx, dbgen.InsertPaperDayParams{StrategyID: d.StrategyID, Date: d.Date, RecordedAt: formatTime(d.RecordedAt), Levels: string(text), Value: d.Value}); err != nil {
			return err
		}
	}
	return tx.Commit()
}
