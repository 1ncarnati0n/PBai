package sqlite

import (
	"context"
	"errors"
	"path/filepath"
	"testing"

	"github.com/1ncarnati0n/PBai_backEnd/internal/domain"
)

func TestOpenMigratesAndSetsPragmas(t *testing.T) {
	ctx := context.Background()
	path := filepath.Join(t.TempDir(), "mock", "pbai.db")

	db, v1, err := Open(ctx, path)
	if err != nil {
		t.Fatal(err)
	}
	if v1 < 1 {
		t.Fatalf("schema version = %d, want >= 1", v1)
	}
	for pragma, want := range map[string]string{"journal_mode": "wal", "foreign_keys": "1", "busy_timeout": "5000"} {
		var got string
		if err := db.QueryRow("PRAGMA " + pragma).Scan(&got); err != nil {
			t.Fatal(err)
		}
		if got != want {
			t.Errorf("PRAGMA %s = %q, want %q", pragma, got, want)
		}
	}
	db.Close()

	// Reopening an up-to-date database must be a no-op.
	db, v2, err := Open(ctx, path)
	if err != nil {
		t.Fatal(err)
	}
	defer db.Close()
	if v2 != v1 {
		t.Fatalf("version after reopen = %d, want %d", v2, v1)
	}
}

func TestStoreRefusesAnotherSource(t *testing.T) {
	ctx := context.Background()
	db, _, err := Open(ctx, filepath.Join(t.TempDir(), "pbai.db"))
	if err != nil {
		t.Fatal(err)
	}
	defer db.Close()
	for _, tc := range []struct {
		source string
		ok     bool
	}{{"mock", true}, {"mock", true}, {"live", false}} {
		if _, err := NewStore(ctx, db, tc.source); (err == nil) != tc.ok {
			t.Errorf("open as %s: err = %v, want ok=%v", tc.source, err, tc.ok)
		}
	}
}

// A failure halfway must not leave a partial snapshot behind.
func TestSnapshotIsAllOrNothing(t *testing.T) {
	ctx := context.Background()
	db, _, err := Open(ctx, filepath.Join(t.TempDir(), "pbai.db"))
	if err != nil {
		t.Fatal(err)
	}
	defer db.Close()
	s, err := NewStore(ctx, db, "mock")
	if err != nil {
		t.Fatal(err)
	}
	if err := s.AddAccount(ctx, domain.Account{ID: "a", ProviderRef: "1"}); err != nil {
		t.Fatal(err)
	}
	h := domain.Holding{Market: domain.MarketKR, Code: "005930", Currency: domain.KRW}
	if err := s.AddSnapshot(ctx, domain.Snapshot{ID: "s", AccountID: "a", Source: "mock", Holdings: []domain.Holding{h, h}}); err == nil {
		t.Fatal("the same holding twice was stored")
	}
	if _, err := s.Snapshot(ctx, "s"); !errors.Is(err, domain.ErrNotFound) {
		t.Fatalf("partial snapshot left: err = %v", err)
	}
}
