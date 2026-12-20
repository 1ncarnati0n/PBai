// Package app holds the use-case services (ARCHITECTURE §9-1). REST handlers,
// agent tools and jobs call these and nothing below them, so the data-quality
// gate and the account scope are applied in one place.
package app

import (
	"context"
	"errors"

	"github.com/1ncarnati0n/PBai_backEnd/internal/analytics"
	"github.com/1ncarnati0n/PBai_backEnd/internal/marketdata"
)

// ErrUnavailable: this server's source has no provider yet (live before stage 3).
var ErrUnavailable = errors.New("no provider for this source yet")

// PortfolioView is analytics plus the gate decisions.
type PortfolioView struct {
	analytics.Analytics
	Gates Gates `json:"gates"`
}

type Portfolio struct{ provider marketdata.Provider }

// NewPortfolio accepts a nil provider; calls then return ErrUnavailable.
func NewPortfolio(p marketdata.Provider) *Portfolio { return &Portfolio{provider: p} }

// Current reads the account and computes the view.
// shortcut: fetches on every call and stores nothing; becomes capture + read of stored snapshots (§9-9 step 2).
func (s *Portfolio) Current(ctx context.Context) (PortfolioView, error) {
	if s.provider == nil {
		return PortfolioView{}, ErrUnavailable
	}
	snap, err := s.provider.Snapshot(ctx)
	if err != nil {
		return PortfolioView{}, err
	}
	a := analytics.Compute(snap, nil)
	return PortfolioView{Analytics: a, Gates: Gate(a.Quality)}, nil
}
