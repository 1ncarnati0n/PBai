package app

import (
	"cmp"
	"context"
	"slices"
	"time"

	"github.com/shopspring/decimal"

	"github.com/1ncarnati0n/PBai_backEnd/internal/classify"
	"github.com/1ncarnati0n/PBai_backEnd/internal/domain"
)

// maxHistoryDays bounds one response; every point reads a whole snapshot.
const maxHistoryDays = 400

// HistoryView is one point per Korean day: that day's last complete snapshot,
// under today's classification and groups.
type HistoryView struct {
	Points         []HistoryPoint   `json:"points" doc:"Oldest first"`
	Underlyings    []classify.Asset `json:"underlyings" doc:"Every underlying held on some day; the latest day's largest first"`
	IncompleteDays []string         `json:"incompleteDays" doc:"Days left out because every snapshot of the day lacks cash or the rate"`
	Truncated      bool             `json:"truncated" doc:"True when older days were cut off"`
}

type HistoryPoint struct {
	Date            string            `json:"date" doc:"Korean day, YYYY-MM-DD"`
	SnapshotID      string            `json:"snapshotId"`
	CapturedAt      time.Time         `json:"capturedAt"`
	TotalKRW        decimal.Decimal   `json:"totalKrw" doc:"Includes deposits and withdrawals, so its change is not a return"`
	FxUSDKRW        decimal.Decimal   `json:"fxUsdKrw"`
	USDEffectivePct decimal.Decimal   `json:"usdEffectivePct"`
	GrossPct        *decimal.Decimal  `json:"grossPct" nullable:"true" doc:"Market exposure; null when a factor is unknown"`
	Exposures       []HistoryExposure `json:"exposures" doc:"Underlyings held that day; one not listed was not held (0)"`
}

type HistoryExposure struct {
	ID       string           `json:"id"`
	GrossPct *decimal.Decimal `json:"grossPct" nullable:"true"`
}

// History never calls the provider.
func (s *Portfolio) History(ctx context.Context, accountID string) (HistoryView, error) {
	if _, err := s.store.Account(ctx, accountID); err != nil {
		return HistoryView{}, err
	}
	zone, err := domain.MarketKR.Zone()
	if err != nil {
		return HistoryView{}, err
	}
	chosen, incomplete, truncated, err := s.days(ctx, accountID)
	if err != nil {
		return HistoryView{}, err
	}
	out := HistoryView{Points: []HistoryPoint{}, Underlyings: []classify.Asset{}, IncompleteDays: incomplete, Truncated: truncated}

	labels := map[string]string{}
	for _, x := range chosen {
		snap, err := s.store.Snapshot(ctx, x.ID)
		if err != nil {
			return HistoryView{}, err
		}
		v, err := s.view(ctx, snap, nil)
		if err != nil {
			return HistoryView{}, err
		}
		p := HistoryPoint{
			Date: snap.CapturedAt.In(zone).Format(time.DateOnly), SnapshotID: snap.ID, CapturedAt: snap.CapturedAt,
			TotalKRW: v.TotalKRW, FxUSDKRW: v.FxUSDKRW, USDEffectivePct: v.CurrencyExposure.USDEffectivePct,
			GrossPct: v.MarketExposure.GrossPct, Exposures: []HistoryExposure{},
		}
		for _, g := range v.Underlyings.Groups {
			p.Exposures = append(p.Exposures, HistoryExposure{g.ID, g.GrossPct})
			labels[g.ID] = g.Label // the newest name wins
		}
		out.Points = append(out.Points, p)
	}
	if n := len(out.Points); n > 0 {
		for _, e := range out.Points[n-1].Exposures { // already largest first
			out.Underlyings = append(out.Underlyings, classify.Asset{ID: e.ID, Label: labels[e.ID]})
			delete(labels, e.ID)
		}
	}
	var past []classify.Asset
	for id, label := range labels {
		past = append(past, classify.Asset{ID: id, Label: label})
	}
	slices.SortFunc(past, func(a, b classify.Asset) int { return cmp.Or(cmp.Compare(a.Label, b.Label), cmp.Compare(a.ID, b.ID)) })
	out.Underlyings = append(out.Underlyings, past...)
	return out, nil
}

// days picks one snapshot per Korean day, the day's last complete one, oldest
// first. incomplete lists the days that have none.
func (s *Portfolio) days(ctx context.Context, accountID string) (chosen []domain.Snapshot, incomplete []string, truncated bool, err error) {
	// Every snapshot up to now, newest first.
	all, err := s.store.SnapshotsBefore(ctx, domain.Snapshot{AccountID: accountID, CapturedAt: s.now().Add(time.Hour)})
	if err != nil {
		return nil, nil, false, err
	}
	zone, err := domain.MarketKR.Zone()
	if err != nil {
		return nil, nil, false, err
	}
	// Newest first, so the first complete snapshot met for a day is that day's last.
	picked, lacking := map[string]bool{}, map[string]bool{}
	for _, x := range all {
		d := x.CapturedAt.In(zone).Format(time.DateOnly)
		if picked[d] {
			continue
		}
		if _, fx := x.Fx(); Gate(domain.QualityOf(x, fx)).PeriodChange.State != Allowed {
			lacking[d] = true
			continue
		}
		if len(chosen) == maxHistoryDays {
			truncated = true
			break
		}
		chosen = append(chosen, x)
		picked[d] = true
		delete(lacking, d)
	}
	slices.Reverse(chosen)
	incomplete = []string{}
	for d := range lacking {
		incomplete = append(incomplete, d)
	}
	slices.Sort(incomplete)
	return chosen, incomplete, truncated, nil
}
