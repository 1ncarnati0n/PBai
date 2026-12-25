package sqlite

import (
	"context"
	"database/sql"
	"time"

	"github.com/1ncarnati0n/PBai_backEnd/internal/domain"
	"github.com/1ncarnati0n/PBai_backEnd/internal/storage/sqlite/dbgen"
)

// AddProfile stores a new version. One that already exists is ErrConflict, never overwritten.
func (s *Store) AddProfile(ctx context.Context, r domain.ProfileRevision) error {
	p := dbgen.InsertProfileParams{Version: r.Version, SavedAt: formatTime(r.SavedAt), Name: r.Profile.Name, IncomeBand: string(r.Profile.IncomeBand)}
	if y := r.Profile.BirthYear; y != nil {
		p.BirthYear = sql.NullInt64{Int64: int64(*y), Valid: true}
	}
	n, err := s.q.InsertProfile(ctx, p)
	if err == nil && n == 0 {
		return domain.ErrConflict
	}
	return err
}

// LatestProfile is ErrNotFound before the first save.
func (s *Store) LatestProfile(ctx context.Context) (domain.ProfileRevision, error) {
	r, err := s.q.LatestProfile(ctx)
	if err != nil {
		return domain.ProfileRevision{}, notFound(err)
	}
	at, err := time.Parse(timeLayout, r.SavedAt)
	out := domain.ProfileRevision{Version: r.Version, SavedAt: at, Profile: domain.Profile{Name: r.Name, IncomeBand: domain.IncomeBand(r.IncomeBand)}}
	if r.BirthYear.Valid {
		y := int(r.BirthYear.Int64)
		out.Profile.BirthYear = &y
	}
	return out, err
}
