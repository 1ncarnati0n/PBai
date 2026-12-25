package app

import (
	"context"
	"errors"
	"fmt"
	"strings"
	"time"

	"github.com/shopspring/decimal"

	"github.com/1ncarnati0n/PBai_backEnd/internal/domain"
)

type ProfileStore interface {
	AddProfile(ctx context.Context, r domain.ProfileRevision) error
	LatestProfile(ctx context.Context) (domain.ProfileRevision, error)
}

type ProfileView struct {
	Version int64          `json:"version" doc:"0 when nothing is saved yet"`
	SavedAt *time.Time     `json:"savedAt" nullable:"true"`
	Profile domain.Profile `json:"profile"`
	// What follows from the answers; null without them.
	PensionYear      *int             `json:"pensionYear" nullable:"true" doc:"The year the user reaches the age a pension account can be drawn from"`
	PensionCreditPct *decimal.Decimal `json:"pensionCreditPct" nullable:"true" doc:"Tax credit on pension payments, local tax included"`
	CheckedOn        string           `json:"checkedOn" doc:"When the tax rules were checked against the law"`
}

// Profiles keeps what the user says about themselves.
type Profiles struct {
	store ProfileStore
	now   func() time.Time
}

func NewProfiles(s ProfileStore) *Profiles { return &Profiles{store: s, now: time.Now} }

func (s *Profiles) Get(ctx context.Context) (ProfileView, error) {
	r, err := s.store.LatestProfile(ctx)
	if errors.Is(err, ErrNotFound) {
		return s.view(domain.ProfileRevision{Profile: domain.Profile{IncomeBand: domain.IncomeUnknown}}), nil
	}
	if err != nil {
		return ProfileView{}, err
	}
	return s.view(r), nil
}

// Save adds a version on top of base, the version the caller edited.
func (s *Profiles) Save(ctx context.Context, base int64, p domain.Profile) (ProfileView, error) {
	p.Name = strings.TrimSpace(p.Name)
	if y := p.BirthYear; y != nil && (*y < 1900 || *y > s.now().In(korea).Year()) {
		return ProfileView{}, fmt.Errorf("%w: 출생연도가 올바르지 않습니다", ErrInvalid)
	}
	latest, err := s.store.LatestProfile(ctx)
	if err != nil && !errors.Is(err, ErrNotFound) {
		return ProfileView{}, err
	}
	if base != latest.Version {
		return ProfileView{}, ErrConflict
	}
	r := domain.ProfileRevision{Version: base + 1, SavedAt: s.now().UTC(), Profile: p}
	if err := s.store.AddProfile(ctx, r); err != nil {
		return ProfileView{}, err
	}
	return s.view(r), nil
}

func (s *Profiles) view(r domain.ProfileRevision) ProfileView {
	v := ProfileView{Version: r.Version, Profile: r.Profile}
	if r.Version > 0 {
		v.SavedAt = &r.SavedAt
	}
	limits := taxLimitsOn(s.now())
	if limits == nil {
		return v
	}
	v.CheckedOn = limits.CheckedOn
	if y := r.Profile.BirthYear; y != nil {
		at := *y + limits.PensionAge
		v.PensionYear = &at
	}
	switch r.Profile.IncomeBand {
	case domain.IncomeLow:
		v.PensionCreditPct = &limits.PensionCreditPctLow
	case domain.IncomeHigh:
		v.PensionCreditPct = &limits.PensionCreditPctHigh
	}
	return v
}
