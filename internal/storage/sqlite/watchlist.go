package sqlite

import (
	"context"
	"time"

	"github.com/1ncarnati0n/PBai_backEnd/internal/domain"
	"github.com/1ncarnati0n/PBai_backEnd/internal/storage/sqlite/dbgen"
)

// AddWatch adds an item; one already listed keeps its place and takes the new name.
func (s *Store) AddWatch(ctx context.Context, w domain.WatchItem) error {
	return s.q.UpsertWatch(ctx, dbgen.UpsertWatchParams{Market: string(w.Market), Code: w.Code, Name: w.Name, AddedAt: formatTime(w.AddedAt)})
}

func (s *Store) RemoveWatch(ctx context.Context, m domain.Market, code string) error {
	n, err := s.q.DeleteWatch(ctx, dbgen.DeleteWatchParams{Market: string(m), Code: code})
	if err == nil && n == 0 {
		return domain.ErrNotFound
	}
	return err
}

// ReorderWatch puts the list in the given order, which must name every item once.
func (s *Store) ReorderWatch(ctx context.Context, order []domain.WatchKey) error {
	tx, err := s.db.BeginTx(ctx, nil)
	if err != nil {
		return err
	}
	defer tx.Rollback()
	q := s.q.WithTx(tx)
	rows, err := q.ListWatch(ctx)
	if err != nil {
		return err
	}
	seen := map[domain.WatchKey]bool{}
	for i, k := range order {
		n, err := q.SetWatchPosition(ctx, dbgen.SetWatchPositionParams{Position: int64(i + 1), Market: string(k.Market), Code: k.Code})
		if err != nil {
			return err
		}
		if n == 0 || seen[k] {
			return domain.ErrStaleOrder
		}
		seen[k] = true
	}
	if len(seen) != len(rows) {
		return domain.ErrStaleOrder
	}
	return tx.Commit()
}

// Watchlist is in the user's order; a new item goes last.
func (s *Store) Watchlist(ctx context.Context) ([]domain.WatchItem, error) {
	rows, err := s.q.ListWatch(ctx)
	if err != nil {
		return nil, err
	}
	out := make([]domain.WatchItem, len(rows))
	for i, r := range rows {
		at, err := time.Parse(timeLayout, r.AddedAt)
		if err != nil {
			return nil, err
		}
		out[i] = domain.WatchItem{Market: domain.Market(r.Market), Code: r.Code, Name: r.Name, AddedAt: at}
	}
	return out, nil
}
