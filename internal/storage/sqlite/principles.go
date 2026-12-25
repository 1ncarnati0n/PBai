package sqlite

import (
	"context"
	"encoding/json"
	"fmt"
	"time"

	"github.com/1ncarnati0n/PBai_backEnd/internal/domain"
	"github.com/1ncarnati0n/PBai_backEnd/internal/storage/sqlite/dbgen"
)

// AddPrinciples stores a new version. One that already exists is ErrConflict, never overwritten.
func (s *Store) AddPrinciples(ctx context.Context, r domain.PrinciplesRevision) error {
	body, err := json.Marshal(r.Principles)
	if err != nil {
		return err
	}
	n, err := s.q.InsertPrinciples(ctx, dbgen.InsertPrinciplesParams{Version: r.Version, SavedAt: formatTime(r.SavedAt), Body: string(body)})
	if err == nil && n == 0 {
		return domain.ErrConflict
	}
	return err
}

// PrinciplesHistory lists every version, newest first.
func (s *Store) PrinciplesHistory(ctx context.Context) ([]domain.PrinciplesRevision, error) {
	rows, err := s.q.ListPrinciples(ctx)
	if err != nil {
		return nil, err
	}
	out := make([]domain.PrinciplesRevision, len(rows))
	for i, r := range rows {
		out[i].Version = r.Version
		if out[i].SavedAt, err = time.Parse(timeLayout, r.SavedAt); err != nil {
			return nil, err
		}
		if err := json.Unmarshal([]byte(r.Body), &out[i].Principles); err != nil {
			return nil, fmt.Errorf("principles version %d: %w", r.Version, err)
		}
	}
	return out, nil
}
