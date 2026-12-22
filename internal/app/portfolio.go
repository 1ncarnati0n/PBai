// Package app holds the use-case services (ARCHITECTURE §9-1). REST handlers,
// agent tools and jobs call these and nothing below them, so the data-quality
// gate and the account scope are applied in one place.
package app

import (
	"context"
	"errors"
	"fmt"
	"time"

	"github.com/google/uuid"
	"github.com/shopspring/decimal"
	"golang.org/x/sync/singleflight"

	"github.com/1ncarnati0n/PBai_backEnd/internal/analytics"
	"github.com/1ncarnati0n/PBai_backEnd/internal/classify"
	"github.com/1ncarnati0n/PBai_backEnd/internal/domain"
	"github.com/1ncarnati0n/PBai_backEnd/internal/marketdata"
)

var (
	// ErrUnavailable: the service runs without a provider, or the provider lists no account.
	ErrUnavailable = errors.New("조회할 수 있는 계좌가 없습니다")
	ErrNotFound    = domain.ErrNotFound
	ErrInvalid     = errors.New("요청을 처리할 수 없습니다")

	// Provider failures, named here because the transport may not import marketdata.
	ErrUpstream            = marketdata.ErrUpstream
	ErrUpstreamForbidden   = marketdata.ErrForbidden
	ErrUpstreamCredentials = marketdata.ErrCredentials
	ErrUnknownSymbol       = marketdata.ErrUnknownSymbol
)

// RateLimitError carries how long the provider asked to wait.
type RateLimitError = marketdata.RateLimitError

// captureTimeout bounds a capture, which outlives the request that started it.
const captureTimeout = 30 * time.Second

// Store is what the services need from storage. Missing records are ErrNotFound.
type Store interface {
	AddAccount(ctx context.Context, a domain.Account) error
	Accounts(ctx context.Context) ([]domain.Account, error)
	Account(ctx context.Context, id string) (domain.Account, error)
	AddSnapshot(ctx context.Context, s domain.Snapshot) error
	Snapshot(ctx context.Context, id string) (domain.Snapshot, error)
	LatestSnapshot(ctx context.Context, accountID string) (domain.Snapshot, error)
	SnapshotsBefore(ctx context.Context, s domain.Snapshot) ([]domain.Snapshot, error)
	PutClassification(ctx context.Context, c domain.AssignedClassification, at time.Time) error
	DeleteClassification(ctx context.Context, m domain.Market, code string) error
	Classifications(ctx context.Context) ([]domain.AssignedClassification, error)
	PutUnderlying(ctx context.Context, u domain.AssignedUnderlying, at time.Time) error
	DeleteUnderlying(ctx context.Context, m domain.Market, code string) error
	Underlyings(ctx context.Context) ([]domain.AssignedUnderlying, error)
	PutConcentrationLimit(ctx context.Context, underlying string, maxPct decimal.Decimal, at time.Time) error
	DeleteConcentrationLimit(ctx context.Context, underlying string) error
	ConcentrationLimits(ctx context.Context) (map[string]decimal.Decimal, error)
}

// PortfolioView is the analytics of one stored snapshot, what it was computed
// from, and the gate decisions.
type PortfolioView struct {
	SnapshotID   string                          `json:"snapshotId"`
	AccountID    string                          `json:"accountId"`
	RulesVersion string                          `json:"rulesVersion" doc:"Formula version and hash of the classification rules"`
	Manual       []domain.AssignedClassification `json:"manual" doc:"Saved classifications that decided a holding here"`
	Assumptions  []domain.AssignedClassification `json:"assumptions" doc:"Temporary classifications from this request; empty for the account as recorded"`
	analytics.Analytics
	Concentration analytics.Concentration `json:"concentration" doc:"Underlyings over the limits the user set"`
	Underlyings   analytics.Underlyings   `json:"underlyings" doc:"The holdings grouped by what they follow"`
	Gates         Gates                   `json:"gates"`
}

type Portfolio struct {
	provider marketdata.AccountReader
	store    Store
	now      func() time.Time
	newID    func() string
	captures singleflight.Group
}

// NewPortfolio accepts a nil provider: stored snapshots stay readable and
// captures return ErrUnavailable.
func NewPortfolio(p marketdata.AccountReader, s Store) *Portfolio {
	return &Portfolio{
		provider: p, store: s,
		now:   time.Now,
		newID: func() string { return uuid.Must(uuid.NewV7()).String() },
	}
}

// RegisterAccounts stores the provider's accounts so that each has a stable ID. Run it at startup.
func (s *Portfolio) RegisterAccounts(ctx context.Context) error {
	if s.provider == nil {
		return nil
	}
	refs, err := s.provider.Accounts(ctx)
	if err != nil {
		return err
	}
	for _, r := range refs {
		if err := s.store.AddAccount(ctx, domain.Account{ID: s.newID(), ProviderRef: r.Ref, Masked: r.Masked, CreatedAt: s.now()}); err != nil {
			return err
		}
	}
	return nil
}

// Accounts lists the stored accounts. With none stored it asks the provider
// again, so a server started before its IP was registered recovers by itself.
func (s *Portfolio) Accounts(ctx context.Context) ([]domain.Account, error) {
	accounts, err := s.store.Accounts(ctx)
	if err != nil || len(accounts) > 0 || s.provider == nil {
		return accounts, err
	}
	if err := s.RegisterAccounts(ctx); err != nil {
		return nil, err
	}
	return s.store.Accounts(ctx)
}

// Capture reads the account from the provider and stores a new snapshot. Calls
// for the same account that overlap share one provider read and one snapshot.
func (s *Portfolio) Capture(ctx context.Context, accountID string) (PortfolioView, error) {
	acc, err := s.store.Account(ctx, accountID)
	if err != nil {
		return PortfolioView{}, err
	}
	if s.provider == nil {
		return PortfolioView{}, ErrUnavailable
	}
	// One caller leaving must not cancel the read for the others.
	shared := context.WithoutCancel(ctx)
	done := s.captures.DoChan(acc.ID, func() (any, error) {
		ctx, cancel := context.WithTimeout(shared, captureTimeout)
		defer cancel()
		snap, err := s.provider.Read(ctx, acc.ProviderRef)
		if err != nil {
			return nil, err
		}
		snap.ID, snap.AccountID, snap.AccountMasked, snap.CapturedAt = s.newID(), acc.ID, acc.Masked, s.now().UTC()
		return snap, s.store.AddSnapshot(ctx, snap)
	})
	select {
	case <-ctx.Done():
		return PortfolioView{}, ctx.Err()
	case r := <-done:
		if r.Err != nil {
			return PortfolioView{}, r.Err
		}
		return s.view(ctx, r.Val.(domain.Snapshot), nil)
	}
}

// Latest reads the account's newest stored snapshot. It never calls the provider.
func (s *Portfolio) Latest(ctx context.Context, accountID string) (PortfolioView, error) {
	snap, err := s.store.LatestSnapshot(ctx, accountID)
	if err != nil {
		return PortfolioView{}, err
	}
	return s.view(ctx, snap, nil)
}

// Snapshot reads one stored snapshot, optionally under assumptions. Nothing is saved.
func (s *Portfolio) Snapshot(ctx context.Context, id string, assumptions []domain.AssignedClassification) (PortfolioView, error) {
	snap, err := s.store.Snapshot(ctx, id)
	if err != nil {
		return PortfolioView{}, err
	}
	return s.view(ctx, snap, assumptions)
}

// Current is the first account's newest snapshot, capturing one only when none is stored yet.
func (s *Portfolio) Current(ctx context.Context) (PortfolioView, error) {
	accounts, err := s.Accounts(ctx)
	if err != nil {
		return PortfolioView{}, err
	}
	if len(accounts) == 0 {
		return PortfolioView{}, ErrUnavailable
	}
	v, err := s.Latest(ctx, accounts[0].ID)
	if errors.Is(err, ErrNotFound) {
		return s.Capture(ctx, accounts[0].ID)
	}
	return v, err
}

func (s *Portfolio) Classifications(ctx context.Context) ([]domain.AssignedClassification, error) {
	return s.store.Classifications(ctx)
}

// Classify saves a manual classification. Stored snapshots do not change; every later read applies it.
func (s *Portfolio) Classify(ctx context.Context, c domain.AssignedClassification) (domain.AssignedClassification, error) {
	c, err := normalize(c)
	if err != nil {
		return c, err
	}
	return c, s.store.PutClassification(ctx, c, s.now())
}

// Unclassify removes a manual classification, so the name rules decide again.
func (s *Portfolio) Unclassify(ctx context.Context, m domain.Market, code string) error {
	k := classify.KeyOf(m, code)
	return s.store.DeleteClassification(ctx, k.Market, k.Code)
}

// Follow saves what a security follows. Stored snapshots do not change; every later read applies it.
func (s *Portfolio) Follow(ctx context.Context, u domain.AssignedUnderlying) (domain.AssignedUnderlying, error) {
	u.Code = classify.KeyOf(u.Market, u.Code).Code
	if !classify.ValidUnderlying(u.Underlying) {
		return u, fmt.Errorf("%w: 기초자산 %q을(를) 알 수 없습니다", ErrInvalid, u.Underlying)
	}
	return u, s.store.PutUnderlying(ctx, u, s.now())
}

// Unfollow removes a saved choice, so the rules decide again.
func (s *Portfolio) Unfollow(ctx context.Context, m domain.Market, code string) error {
	k := classify.KeyOf(m, code)
	return s.store.DeleteUnderlying(ctx, k.Market, k.Code)
}

// maxLimitPct leaves room for leverage: gross exposure can pass 100%.
var maxLimitPct = decimal.NewFromInt(500)

// SetConcentrationLimit saves the user's limit for one underlying, or for all
// others with domain.DefaultLimit. PBai suggests no number of its own.
func (s *Portfolio) SetConcentrationLimit(ctx context.Context, underlying string, maxPct decimal.Decimal) error {
	if underlying != domain.DefaultLimit && !classify.ValidUnderlying(underlying) {
		return fmt.Errorf("%w: 기초자산 %q을(를) 알 수 없습니다", ErrInvalid, underlying)
	}
	if !maxPct.IsPositive() || maxPct.GreaterThan(maxLimitPct) {
		return fmt.Errorf("%w: 한도는 0보다 크고 %s 이하인 퍼센트여야 합니다", ErrInvalid, maxLimitPct)
	}
	return s.store.PutConcentrationLimit(ctx, underlying, maxPct, s.now())
}

func (s *Portfolio) RemoveConcentrationLimit(ctx context.Context, underlying string) error {
	return s.store.DeleteConcentrationLimit(ctx, underlying)
}

// view applies assumptions > manual > name rules, then computes.
func (s *Portfolio) view(ctx context.Context, snap domain.Snapshot, assumptions []domain.AssignedClassification) (PortfolioView, error) {
	held := map[classify.Key]bool{}
	for _, h := range snap.Holdings {
		held[classify.KeyOf(h.Market, h.Code)] = true
	}
	overrides := classify.Overrides{}
	assumed := []domain.AssignedClassification{}
	for _, a := range assumptions {
		a, err := normalize(a)
		if err != nil {
			return PortfolioView{}, err
		}
		k := classify.Key{Market: a.Market, Code: a.Code}
		if !held[k] {
			return PortfolioView{}, fmt.Errorf("%w: %s 종목 %s은(는) 이 스냅샷에 없습니다", ErrInvalid, a.Market, a.Code)
		}
		if _, dup := overrides[k]; dup {
			return PortfolioView{}, fmt.Errorf("%w: %s 종목 %s의 가정이 두 번 들어 있습니다", ErrInvalid, a.Market, a.Code)
		}
		overrides[k] = a.Classification()
		assumed = append(assumed, a)
	}
	saved, err := s.store.Classifications(ctx)
	if err != nil {
		return PortfolioView{}, err
	}
	manual := []domain.AssignedClassification{}
	for _, m := range saved {
		k := classify.Key{Market: m.Market, Code: m.Code}
		if _, replaced := overrides[k]; replaced || !held[k] {
			continue
		}
		overrides[k] = m.Classification()
		manual = append(manual, m)
	}
	groups, err := s.store.Underlyings(ctx)
	if err != nil {
		return PortfolioView{}, err
	}
	follows := map[classify.Key]string{}
	for _, u := range groups {
		// An asset later dropped from the table falls back to the rules.
		if classify.ValidUnderlying(u.Underlying) {
			follows[classify.Key{Market: u.Market, Code: u.Code}] = u.Underlying
		}
	}
	limits, err := s.store.ConcentrationLimits(ctx)
	if err != nil {
		return PortfolioView{}, err
	}
	a := analytics.Compute(snap, overrides)
	grouped, gates := analytics.GroupByUnderlying(a, follows), Gate(a.Quality)
	return PortfolioView{
		SnapshotID: snap.ID, AccountID: snap.AccountID, RulesVersion: analytics.Version + "-" + classify.RulesVersion,
		Manual: manual, Assumptions: assumed, Analytics: a,
		Underlyings: grouped, Gates: gates,
		Concentration: analytics.CheckConcentration(grouped, limits, gates.RuleWarnings.State == Withheld),
	}, nil
}

func normalize(c domain.AssignedClassification) (domain.AssignedClassification, error) {
	c.Code = classify.KeyOf(c.Market, c.Code).Code
	if c.Code == "" {
		return c, fmt.Errorf("%w: 종목 코드가 비어 있습니다", ErrInvalid)
	}
	if err := c.Check(); err != nil {
		return c, fmt.Errorf("%w: %w", ErrInvalid, err)
	}
	return c, nil
}
