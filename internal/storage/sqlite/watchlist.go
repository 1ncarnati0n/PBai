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

// Watchlist is in the order the items were added.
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
