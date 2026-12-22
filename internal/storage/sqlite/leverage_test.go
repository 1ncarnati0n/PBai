package sqlite

import (
	"context"
	"path/filepath"
	"testing"

	"github.com/shopspring/decimal"

	"github.com/1ncarnati0n/PBai_backEnd/internal/domain"
)

// An unknown factor must come back unknown, not as 0 or 1.
func TestLeverageRoundTrip(t *testing.T) {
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
	snap := domain.Snapshot{ID: "s", AccountID: "a", Source: "mock", Holdings: []domain.Holding{
		{Market: domain.MarketKR, Code: "252670", Currency: domain.KRW, Leverage: new(decimal.RequireFromString("-0.5"))},
		{Market: domain.MarketUS, Code: "CLSE", Currency: domain.USD},
	}}
	if err := s.AddSnapshot(ctx, snap); err != nil {
		t.Fatal(err)
	}
	got, err := s.Snapshot(ctx, "s")
	if err != nil {
		t.Fatal(err)
	}
	if v := got.Holdings[0].Leverage; v == nil || v.String() != "-0.5" || got.Holdings[1].Leverage != nil {
		t.Errorf("factors = %v, %v", v, got.Holdings[1].Leverage)
	}
}
