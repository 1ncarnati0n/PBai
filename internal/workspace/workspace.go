// Package workspace stores the frontend's dock layouts.
package workspace

import (
	"context"
	"database/sql"
	"encoding/json"
	"errors"
	"fmt"
	"time"

	"github.com/1ncarnati0n/PBai_backEnd/internal/storage/sqlite/dbgen"
)

// A dock layout is a few KiB; this only stops a broken client from storing megabytes.
const maxLayoutBytes = 256 << 10

var (
	ErrNotFound = errors.New("workspace not found")
	ErrInvalid  = errors.New("invalid layout")
)

type Workspace struct {
	ID            string
	SchemaVersion int
	Layout        json.RawMessage
	UpdatedAt     time.Time
}

type Service struct{ q *dbgen.Queries }

func NewService(db *sql.DB) *Service { return &Service{q: dbgen.New(db)} }

func (s *Service) Get(ctx context.Context, id string) (Workspace, error) {
	row, err := s.q.GetWorkspace(ctx, id)
	if errors.Is(err, sql.ErrNoRows) {
		return Workspace{}, ErrNotFound
	}
	if err != nil {
		return Workspace{}, err
	}
	at, err := time.Parse(time.RFC3339Nano, row.UpdatedAt)
	if err != nil {
		return Workspace{}, err
	}
	return Workspace{ID: row.ID, SchemaVersion: int(row.SchemaVersion), Layout: json.RawMessage(row.Layout), UpdatedAt: at}, nil
}

func (s *Service) Put(ctx context.Context, id string, schemaVersion int, layout json.RawMessage) (Workspace, error) {
	if err := validateLayout(schemaVersion, layout); err != nil {
		return Workspace{}, errors.Join(ErrInvalid, err)
	}
	w := Workspace{ID: id, SchemaVersion: schemaVersion, Layout: layout, UpdatedAt: time.Now().UTC()}
	err := s.q.UpsertWorkspace(ctx, dbgen.UpsertWorkspaceParams{
		ID: id, SchemaVersion: int64(schemaVersion), Layout: string(layout), UpdatedAt: w.UpdatedAt.Format(time.RFC3339Nano),
	})
	return w, err
}

// validateLayout decides which layouts the backend accepts. The layout JSON
// itself is the frontend's format (dockview's toJSON output); the backend
// cannot read it, only guard what it stores.
func validateLayout(schemaVersion int, layout json.RawMessage) error {
	switch {
	case schemaVersion < 1:
		return fmt.Errorf("schema version must be 1 or higher, got %d", schemaVersion)
	case len(layout) > maxLayoutBytes:
		return fmt.Errorf("layout is %d bytes, limit is %d", len(layout), maxLayoutBytes)
	case string(layout) == "{}":
		// Restoring an empty layout would leave a blank screen; keep the stored one instead.
		return errors.New("layout is empty")
	}
	// Other versions are stored as sent: the frontend falls back to its default
	// layout when it reads a version it does not know.
	return nil
}
