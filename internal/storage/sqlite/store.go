package sqlite

import (
	"context"
	"database/sql"
	"errors"
	"fmt"
	"time"

	"github.com/shopspring/decimal"

	"github.com/1ncarnati0n/PBai_backEnd/internal/domain"
	"github.com/1ncarnati0n/PBai_backEnd/internal/storage/sqlite/dbgen"
)

// Fixed width: RFC3339Nano drops trailing zeros, which breaks text ordering.
const timeLayout = "2006-01-02T15:04:05.000000000Z"

// Store keeps accounts, snapshots and manual classifications of one data source.
type Store struct {
	db     *sql.DB
	q      *dbgen.Queries
	source string
}

// NewStore ties the database to source on first use and refuses any other
// source afterwards, so a copied file cannot mix mock and live records.
func NewStore(ctx context.Context, db *sql.DB, source string) (*Store, error) {
	q := dbgen.New(db)
	if err := q.InitSource(ctx, source); err != nil {
		return nil, fmt.Errorf("record data source: %w", err)
	}
	got, err := q.GetSource(ctx)
	if err != nil {
		return nil, fmt.Errorf("read data source: %w", err)
	}
	if got != source {
		return nil, fmt.Errorf("database holds %s data, refusing to open it as %s", got, source)
	}
	return &Store{db: db, q: q, source: source}, nil
}

// AddAccount stores a new account; one already known by its ProviderRef stays as it is.
func (s *Store) AddAccount(ctx context.Context, a domain.Account) error {
	return s.q.InsertAccount(ctx, dbgen.InsertAccountParams{
		ID: a.ID, ProviderRef: a.ProviderRef, Masked: a.Masked, CreatedAt: formatTime(a.CreatedAt),
	})
}

// Accounts lists the accounts, oldest first.
func (s *Store) Accounts(ctx context.Context) ([]domain.Account, error) {
	rows, err := s.q.ListAccounts(ctx)
	if err != nil {
		return nil, err
	}
	out := make([]domain.Account, len(rows))
	for i, r := range rows {
		if out[i], err = account(r); err != nil {
			return nil, err
		}
	}
	return out, nil
}

func (s *Store) Account(ctx context.Context, id string) (domain.Account, error) {
	r, err := s.q.GetAccount(ctx, id)
	if err != nil {
		return domain.Account{}, notFound(err)
	}
	return account(r)
}

// AddSnapshot inserts the snapshot and all its rows, or nothing.
func (s *Store) AddSnapshot(ctx context.Context, snap domain.Snapshot) error {
	if snap.Source != s.source {
		return fmt.Errorf("snapshot source %q does not match the %s database", snap.Source, s.source)
	}
	tx, err := s.db.BeginTx(ctx, nil)
	if err != nil {
		return err
	}
	defer tx.Rollback()
	q := s.q.WithTx(tx) // the pool has one connection: using s.q here would wait forever
	if err := q.InsertSnapshot(ctx, dbgen.InsertSnapshotParams{ID: snap.ID, AccountID: snap.AccountID, CapturedAt: formatTime(snap.CapturedAt)}); err != nil {
		return err
	}
	for i, h := range snap.Holdings {
		if err := q.InsertHolding(ctx, dbgen.InsertHoldingParams{
			SnapshotID: snap.ID, Position: int64(i), Market: string(h.Market), Code: h.Code, Name: h.Name, Currency: string(h.Currency),
			Quantity: h.Quantity.String(), AvgPrice: h.AvgPrice.String(), LastPrice: h.LastPrice.String(),
			Evaluation: h.Evaluation.String(), Purchase: h.Purchase.String(), ProfitLoss: h.ProfitLoss.String(), Leverage: optional(h.Leverage),
			DailyProfitLoss: optional(h.DailyProfitLoss), ProfitLossAfterCost: optional(h.ProfitLossAfterCost),
		}); err != nil {
			return fmt.Errorf("holding %s: %w", h.Code, err)
		}
	}
	for _, it := range snap.Items {
		if err := q.InsertItem(ctx, dbgen.InsertItemParams{SnapshotID: snap.ID, Item: string(it.Kind), Status: string(it.Status), Value: optional(it.Value), Detail: it.Detail}); err != nil {
			return fmt.Errorf("item %s: %w", it.Kind, err)
		}
	}
	return tx.Commit()
}

func (s *Store) Snapshot(ctx context.Context, id string) (domain.Snapshot, error) {
	r, err := s.q.GetSnapshot(ctx, id)
	if err != nil {
		return domain.Snapshot{}, notFound(err)
	}
	at, err := time.Parse(timeLayout, r.CapturedAt)
	if err != nil {
		return domain.Snapshot{}, err
	}
	snap := domain.Snapshot{ID: r.ID, AccountID: r.AccountID, Source: s.source, CapturedAt: at, AccountMasked: r.Masked}

	holdings, err := s.q.ListHoldings(ctx, id)
	if err != nil {
		return domain.Snapshot{}, err
	}
	var p decimals
	for _, h := range holdings {
		snap.Holdings = append(snap.Holdings, domain.Holding{
			Market: domain.Market(h.Market), Code: h.Code, Name: h.Name, Currency: domain.Currency(h.Currency),
			Quantity: p.parse(h.Quantity), AvgPrice: p.parse(h.AvgPrice), LastPrice: p.parse(h.LastPrice),
			Evaluation: p.parse(h.Evaluation), Purchase: p.parse(h.Purchase), ProfitLoss: p.parse(h.ProfitLoss), Leverage: p.optional(h.Leverage),
			DailyProfitLoss: p.optional(h.DailyProfitLoss), ProfitLossAfterCost: p.optional(h.ProfitLossAfterCost),
		})
	}
	items, err := s.q.ListItems(ctx, id)
	if err != nil {
		return domain.Snapshot{}, err
	}
	for _, r := range items {
		snap.Items = append(snap.Items, domain.Item{Kind: domain.ItemKind(r.Item), Status: domain.ItemStatus(r.Status), Value: p.optional(r.Value), Detail: r.Detail})
	}
	return snap, p.err
}

// SnapshotsBefore lists the account's snapshots older than s, newest first,
// with their items but without holdings: enough to judge whether each is complete.
func (s *Store) SnapshotsBefore(ctx context.Context, snap domain.Snapshot) ([]domain.Snapshot, error) {
	rows, err := s.q.ListItemsBefore(ctx, dbgen.ListItemsBeforeParams{AccountID: snap.AccountID, CapturedAt: formatTime(snap.CapturedAt), ID: snap.ID})
	if err != nil {
		return nil, err
	}
	var out []domain.Snapshot
	var p decimals
	for _, r := range rows {
		if len(out) == 0 || out[len(out)-1].ID != r.ID {
			at, err := time.Parse(timeLayout, r.CapturedAt)
			if err != nil {
				return nil, err
			}
			out = append(out, domain.Snapshot{ID: r.ID, AccountID: snap.AccountID, Source: s.source, CapturedAt: at})
		}
		if r.Item.Valid {
			x := &out[len(out)-1]
			x.Items = append(x.Items, domain.Item{Kind: domain.ItemKind(r.Item.String), Status: domain.ItemStatus(r.Status.String), Value: p.optional(r.Value), Detail: r.Detail.String})
		}
	}
	return out, p.err
}

// LatestSnapshot is the account's newest snapshot, complete or not.
func (s *Store) LatestSnapshot(ctx context.Context, accountID string) (domain.Snapshot, error) {
	id, err := s.q.LatestSnapshotID(ctx, accountID)
	if err != nil {
		return domain.Snapshot{}, notFound(err)
	}
	return s.Snapshot(ctx, id)
}

func (s *Store) PutClassification(ctx context.Context, c domain.AssignedClassification, at time.Time) error {
	return s.q.UpsertClassification(ctx, dbgen.UpsertClassificationParams{
		Market: string(c.Market), Code: c.Code, AssetClass: string(c.AssetClass), FxExposure: string(c.FxExposure), UpdatedAt: formatTime(at),
	})
}

func (s *Store) DeleteClassification(ctx context.Context, m domain.Market, code string) error {
	n, err := s.q.DeleteClassification(ctx, dbgen.DeleteClassificationParams{Market: string(m), Code: code})
	if err == nil && n == 0 {
		return domain.ErrNotFound
	}
	return err
}

func (s *Store) Classifications(ctx context.Context) ([]domain.AssignedClassification, error) {
	rows, err := s.q.ListClassifications(ctx)
	if err != nil {
		return nil, err
	}
	out := make([]domain.AssignedClassification, len(rows))
	for i, r := range rows {
		out[i] = domain.AssignedClassification{
			Market: domain.Market(r.Market), Code: r.Code, AssetClass: domain.AssetClass(r.AssetClass), FxExposure: domain.FxExposure(r.FxExposure),
		}
	}
	return out, nil
}

func account(r dbgen.Account) (domain.Account, error) {
	at, err := time.Parse(timeLayout, r.CreatedAt)
	return domain.Account{ID: r.ID, ProviderRef: r.ProviderRef, Masked: r.Masked, CreatedAt: at}, err
}

func formatTime(t time.Time) string { return t.UTC().Format(timeLayout) }

// optional stores an unknown amount as NULL.
func optional(v *decimal.Decimal) sql.NullString {
	if v == nil {
		return sql.NullString{}
	}
	return sql.NullString{String: v.String(), Valid: true}
}

func notFound(err error) error {
	if errors.Is(err, sql.ErrNoRows) {
		return domain.ErrNotFound
	}
	return err
}

// decimals parses stored amounts and keeps the first failure.
type decimals struct{ err error }

func (p *decimals) parse(s string) decimal.Decimal {
	v, err := decimal.NewFromString(s)
	if err != nil && p.err == nil {
		p.err = fmt.Errorf("stored amount: %w", err)
	}
	return v
}

func (p *decimals) optional(s sql.NullString) *decimal.Decimal {
	if !s.Valid {
		return nil
	}
	v := p.parse(s.String)
	return &v
}
