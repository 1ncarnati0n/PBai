package sqlite

import (
	"context"
	"fmt"
	"time"

	"github.com/1ncarnati0n/PBai_backEnd/internal/domain"
	"github.com/1ncarnati0n/PBai_backEnd/internal/storage/sqlite/dbgen"
)

// AddBarSet inserts the set and all its bars, or nothing.
func (s *Store) AddBarSet(ctx context.Context, set domain.BarSet) error {
	tx, err := s.db.BeginTx(ctx, nil)
	if err != nil {
		return err
	}
	defer tx.Rollback()
	q := s.q.WithTx(tx)
	adjusted := int64(0)
	if set.Adjusted {
		adjusted = 1
	}
	if err := q.InsertBarSet(ctx, dbgen.InsertBarSetParams{
		ID: set.ID, Market: string(set.Market), Code: set.Code, Provider: set.Provider, Adjusted: adjusted, CapturedAt: formatTime(set.CapturedAt),
	}); err != nil {
		return err
	}
	for _, b := range set.Bars {
		if err := q.InsertBar(ctx, dbgen.InsertBarParams{
			SetID: set.ID, TradeDate: b.Date,
			Open: b.Open.String(), High: b.High.String(), Low: b.Low.String(), Close: b.Close.String(), Volume: b.Volume.String(),
		}); err != nil {
			return fmt.Errorf("bar %s: %w", b.Date, err)
		}
	}
	return tx.Commit()
}

func (s *Store) BarSet(ctx context.Context, id string) (domain.BarSet, error) {
	r, err := s.q.GetBarSet(ctx, id)
	if err != nil {
		return domain.BarSet{}, notFound(err)
	}
	at, err := time.Parse(timeLayout, r.CapturedAt)
	if err != nil {
		return domain.BarSet{}, err
	}
	rows, err := s.q.ListBars(ctx, id)
	if err != nil {
		return domain.BarSet{}, err
	}
	set := domain.BarSet{
		ID: r.ID, Market: domain.Market(r.Market), Code: r.Code, Provider: r.Provider, Adjusted: r.Adjusted == 1, CapturedAt: at,
		Bars: make([]domain.Bar, len(rows)),
	}
	var p decimals
	for i, b := range rows {
		set.Bars[i] = domain.Bar{Date: b.TradeDate, Open: p.parse(b.Open), High: p.parse(b.High), Low: p.parse(b.Low), Close: p.parse(b.Close), Volume: p.parse(b.Volume)}
	}
	return set, p.err
}

// LatestBarSet is the security's newest set of adjusted bars.
func (s *Store) LatestBarSet(ctx context.Context, m domain.Market, code string) (domain.BarSet, error) {
	id, err := s.q.LatestAdjustedBarSetID(ctx, dbgen.LatestAdjustedBarSetIDParams{Market: string(m), Code: code})
	if err != nil {
		return domain.BarSet{}, notFound(err)
	}
	return s.BarSet(ctx, id)
}
