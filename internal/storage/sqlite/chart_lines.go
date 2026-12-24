package sqlite

import (
	"context"
	"database/sql"
	"time"

	"github.com/shopspring/decimal"

	"github.com/1ncarnati0n/PBai_backEnd/internal/domain"
	"github.com/1ncarnati0n/PBai_backEnd/internal/storage/sqlite/dbgen"
)

// SaveChartLine adds a line, or moves the one of that id when it is of the same security and kind.
func (s *Store) SaveChartLine(ctx context.Context, l domain.ChartLine) error {
	p := dbgen.UpsertChartLineParams{
		ID: l.ID, Market: string(l.Market), Code: l.Code, Kind: string(l.Kind),
		Date1: l.Points[0].Date, Price1: l.Points[0].Price.String(),
		RefDate: l.RefDate, RefClose: l.RefClose.String(), CreatedAt: formatTime(l.CreatedAt),
	}
	if len(l.Points) > 1 {
		p.Date2 = sql.NullString{String: l.Points[1].Date, Valid: true}
		p.Price2 = sql.NullString{String: l.Points[1].Price.String(), Valid: true}
	}
	n, err := s.q.UpsertChartLine(ctx, p)
	if err == nil && n == 0 {
		return domain.ErrNotFound
	}
	return err
}

func (s *Store) DeleteChartLine(ctx context.Context, m domain.Market, code, id string) error {
	n, err := s.q.DeleteChartLine(ctx, dbgen.DeleteChartLineParams{ID: id, Market: string(m), Code: code})
	if err == nil && n == 0 {
		return domain.ErrNotFound
	}
	return err
}

// ChartLines are in the order they were drawn.
func (s *Store) ChartLines(ctx context.Context, m domain.Market, code string) ([]domain.ChartLine, error) {
	rows, err := s.q.ListChartLines(ctx, dbgen.ListChartLinesParams{Market: string(m), Code: code})
	if err != nil {
		return nil, err
	}
	out := make([]domain.ChartLine, len(rows))
	for i, r := range rows {
		l := domain.ChartLine{ID: r.ID, Market: m, Code: code, Kind: domain.LineKind(r.Kind), RefDate: r.RefDate}
		if l.CreatedAt, err = time.Parse(timeLayout, r.CreatedAt); err != nil {
			return nil, err
		}
		if l.RefClose, err = decimal.NewFromString(r.RefClose); err != nil {
			return nil, err
		}
		for _, p := range []sql.NullString{{String: r.Price1, Valid: true}, r.Price2} {
			if !p.Valid {
				continue
			}
			price, err := decimal.NewFromString(p.String)
			if err != nil {
				return nil, err
			}
			l.Points = append(l.Points, domain.LinePoint{Price: price})
		}
		l.Points[0].Date = r.Date1
		if len(l.Points) > 1 {
			l.Points[1].Date = r.Date2.String
		}
		out[i] = l
	}
	return out, nil
}
