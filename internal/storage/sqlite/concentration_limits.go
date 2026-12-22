package sqlite

import (
	"context"
	"time"

	"github.com/shopspring/decimal"

	"github.com/1ncarnati0n/PBai_backEnd/internal/domain"
	"github.com/1ncarnati0n/PBai_backEnd/internal/storage/sqlite/dbgen"
)

func (s *Store) PutConcentrationLimit(ctx context.Context, underlying string, maxPct decimal.Decimal, at time.Time) error {
	return s.q.UpsertConcentrationLimit(ctx, dbgen.UpsertConcentrationLimitParams{Underlying: underlying, MaxPct: maxPct.String(), UpdatedAt: formatTime(at)})
}

func (s *Store) DeleteConcentrationLimit(ctx context.Context, underlying string) error {
	n, err := s.q.DeleteConcentrationLimit(ctx, underlying)
	if err == nil && n == 0 {
		return domain.ErrNotFound
	}
	return err
}

// ConcentrationLimits is keyed by underlying, domain.DefaultLimit included.
func (s *Store) ConcentrationLimits(ctx context.Context) (map[string]decimal.Decimal, error) {
	rows, err := s.q.ListConcentrationLimits(ctx)
	if err != nil {
		return nil, err
	}
	var p decimals
	out := make(map[string]decimal.Decimal, len(rows))
	for _, r := range rows {
		out[r.Underlying] = p.parse(r.MaxPct)
	}
	return out, p.err
}
