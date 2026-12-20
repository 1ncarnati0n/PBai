package app

import (
	"context"
	"errors"
	"testing"

	"github.com/1ncarnati0n/PBai_backEnd/internal/marketdata/mock"
)

// user-flows task A: the mock account at USD/KRW 1400.
func TestTaskANumbers(t *testing.T) {
	v, err := NewPortfolio(mock.New()).Current(context.Background())
	if err != nil {
		t.Fatal(err)
	}
	if v.TotalKRW.String() != "38883100" || v.CurrencyExposure.USDEffectivePct.String() != "70.58" {
		t.Fatalf("total %s, USD exposure %s; want 38883100, 70.58", v.TotalKRW, v.CurrencyExposure.USDEffectivePct)
	}
}

func TestNoProvider(t *testing.T) {
	if _, err := NewPortfolio(nil).Current(context.Background()); !errors.Is(err, ErrUnavailable) {
		t.Fatalf("err = %v", err)
	}
}
