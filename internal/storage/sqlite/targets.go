package sqlite

import (
	"context"
	"encoding/json"
	"fmt"
	"time"

	"github.com/1ncarnati0n/PBai_backEnd/internal/domain"
	"github.com/1ncarnati0n/PBai_backEnd/internal/storage/sqlite/dbgen"
)

// AddTargets stores a new version. One that already exists is ErrConflict, never overwritten.
func (s *Store) AddTargets(ctx context.Context, r domain.TargetsRevision) error {
	body, err := json.Marshal(r.Targets)
	if err != nil {
		return err
	}
	n, err := s.q.InsertTargets(ctx, dbgen.InsertTargetsParams{AccountID: r.AccountID, Version: r.Version, SavedAt: formatTime(r.SavedAt), Body: string(body)})
	if err == nil && n == 0 {
		return domain.ErrConflict
	}
	return err
}

// LatestTargets is ErrNotFound before the first save.
func (s *Store) LatestTargets(ctx context.Context, accountID string) (domain.TargetsRevision, error) {
	r, err := s.q.LatestTargets(ctx, accountID)
	if err != nil {
		return domain.TargetsRevision{}, notFound(err)
	}
	out := domain.TargetsRevision{AccountID: r.AccountID, Version: r.Version}
	if out.SavedAt, err = time.Parse(timeLayout, r.SavedAt); err != nil {
		return out, err
	}
	if err := json.Unmarshal([]byte(r.Body), &out.Targets); err != nil {
		return out, fmt.Errorf("targets version %d: %w", r.Version, err)
	}
	return out, nil
}
