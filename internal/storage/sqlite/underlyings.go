package sqlite

import (
	"context"
	"time"

	"github.com/1ncarnati0n/PBai_backEnd/internal/domain"
	"github.com/1ncarnati0n/PBai_backEnd/internal/storage/sqlite/dbgen"
)

func (s *Store) PutUnderlying(ctx context.Context, u domain.AssignedUnderlying, at time.Time) error {
	return s.q.UpsertUnderlying(ctx, dbgen.UpsertUnderlyingParams{Market: string(u.Market), Code: u.Code, Underlying: u.Underlying, UpdatedAt: formatTime(at)})
}

func (s *Store) DeleteUnderlying(ctx context.Context, m domain.Market, code string) error {
	n, err := s.q.DeleteUnderlying(ctx, dbgen.DeleteUnderlyingParams{Market: string(m), Code: code})
	if err == nil && n == 0 {
		return domain.ErrNotFound
	}
	return err
}

func (s *Store) Underlyings(ctx context.Context) ([]domain.AssignedUnderlying, error) {
	rows, err := s.q.ListUnderlyings(ctx)
	if err != nil {
		return nil, err
	}
	out := make([]domain.AssignedUnderlying, len(rows))
	for i, r := range rows {
		out[i] = domain.AssignedUnderlying{Market: domain.Market(r.Market), Code: r.Code, Underlying: r.Underlying}
	}
	return out, nil
}
