package sqlite

import (
	"context"
	"database/sql"
	"time"

	"github.com/shopspring/decimal"

	"github.com/1ncarnati0n/PBai_backEnd/internal/domain"
	"github.com/1ncarnati0n/PBai_backEnd/internal/storage/sqlite/dbgen"
)

// AddAlert does nothing when the same thing already has an open alert.
func (s *Store) AddAlert(ctx context.Context, a domain.Alert) error {
	return s.q.InsertAlert(ctx, dbgen.InsertAlertParams{
		ID: a.ID, AccountID: a.AccountID, Kind: string(a.Kind), Subject: a.Subject, Message: a.Message, OpenedAt: formatTime(a.OpenedAt),
	})
}

func (s *Store) OpenAlerts(ctx context.Context) ([]domain.Alert, error) {
	rows, err := s.q.OpenAlerts(ctx)
	if err != nil {
		return nil, err
	}
	return alerts(rows)
}

// RecentAlerts lists the open ones first, then the newest.
func (s *Store) RecentAlerts(ctx context.Context, limit int) ([]domain.Alert, error) {
	rows, err := s.q.RecentAlerts(ctx, int64(limit))
	if err != nil {
		return nil, err
	}
	return alerts(rows)
}

func (s *Store) UnreadAlerts(ctx context.Context) (int64, error) {
	return s.q.CountUnreadAlerts(ctx)
}

func (s *Store) CloseAlert(ctx context.Context, id string, at time.Time) error {
	return s.q.CloseAlert(ctx, dbgen.CloseAlertParams{ClosedAt: sql.NullString{String: formatTime(at), Valid: true}, ID: id})
}

func (s *Store) ReadAlert(ctx context.Context, id string, at time.Time) error {
	return s.q.ReadAlert(ctx, dbgen.ReadAlertParams{ReadAt: sql.NullString{String: formatTime(at), Valid: true}, ID: id})
}

func (s *Store) AddRiskRequest(ctx context.Context, r domain.RiskRequest) error {
	return s.q.InsertRiskRequest(ctx, dbgen.InsertRiskRequestParams{ID: r.ID, Subject: r.Subject, Level: optional(r.Level), RequestedAt: formatTime(r.RequestedAt)})
}

// RiskRequests lists the oldest first.
func (s *Store) RiskRequests(ctx context.Context, subject string) ([]domain.RiskRequest, error) {
	rows, err := s.q.RiskRequests(ctx, subject)
	if err != nil {
		return nil, err
	}
	out := make([]domain.RiskRequest, len(rows))
	for i, r := range rows {
		out[i] = domain.RiskRequest{ID: r.ID, Subject: r.Subject}
		if out[i].RequestedAt, err = time.Parse(timeLayout, r.RequestedAt); err != nil {
			return nil, err
		}
		if r.Level.Valid {
			v, err := decimal.NewFromString(r.Level.String)
			if err != nil {
				return nil, err
			}
			out[i].Level = &v
		}
	}
	return out, nil
}

func alerts(rows []dbgen.Alert) ([]domain.Alert, error) {
	out := make([]domain.Alert, len(rows))
	for i, r := range rows {
		a := domain.Alert{ID: r.ID, AccountID: r.AccountID, Kind: domain.AlertKind(r.Kind), Subject: r.Subject, Message: r.Message}
		var err error
		if a.OpenedAt, err = time.Parse(timeLayout, r.OpenedAt); err != nil {
			return nil, err
		}
		for _, f := range []struct {
			from sql.NullString
			to   **time.Time
		}{{r.ClosedAt, &a.ClosedAt}, {r.ReadAt, &a.ReadAt}} {
			if !f.from.Valid {
				continue
			}
			t, err := time.Parse(timeLayout, f.from.String)
			if err != nil {
				return nil, err
			}
			*f.to = &t
		}
		out[i] = a
	}
	return out, nil
}
