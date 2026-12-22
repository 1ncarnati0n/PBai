package app

import (
	"context"
	"fmt"
	"time"

	"github.com/1ncarnati0n/PBai_backEnd/internal/analytics"
	"github.com/1ncarnati0n/PBai_backEnd/internal/domain"
)

// Baseline is an earlier snapshot a change can start from.
type Baseline struct {
	SnapshotID string    `json:"snapshotId"`
	CapturedAt time.Time `json:"capturedAt"`
}

// ChangeView compares a snapshot with an earlier one of the same account.
type ChangeView struct {
	State     string            `json:"state" enum:"compared,no_baseline,withheld" doc:"withheld: one of the two snapshots is incomplete"`
	Reason    string            `json:"reason" doc:"Why it was withheld; empty otherwise"`
	To        Baseline          `json:"to"`
	From      *Baseline         `json:"from,omitempty" doc:"Absent when there is nothing to compare with"`
	Change    *analytics.Change `json:"change,omitempty" doc:"Present only when compared"`
	Baselines []Baseline        `json:"baselines" doc:"Newest first: every complete snapshot of the same Korean day, and the last complete one of each earlier day"`
	Skipped   int               `json:"skipped" doc:"Earlier snapshots left out of baselines because cash or the rate is missing"`
}

// Change compares snapshot id with fromID. With fromID empty it starts from
// the last complete snapshot of an earlier Korean day, or, when there is none,
// from the oldest complete one of the same day.
func (s *Portfolio) Change(ctx context.Context, id, fromID string) (ChangeView, error) {
	to, err := s.store.Snapshot(ctx, id)
	if err != nil {
		return ChangeView{}, err
	}
	out := ChangeView{State: "no_baseline", To: Baseline{to.ID, to.CapturedAt}, Baselines: []Baseline{}}
	earlier, err := s.store.SnapshotsBefore(ctx, to)
	if err != nil {
		return ChangeView{}, err
	}
	zone, err := domain.MarketKR.Zone()
	if err != nil {
		return ChangeView{}, err
	}
	day := func(t time.Time) string { return t.In(zone).Format(time.DateOnly) }
	today := day(to.CapturedAt)
	usable := func(x domain.Snapshot) bool {
		_, fx := x.Fx()
		return Gate(domain.QualityOf(x, fx)).PeriodChange.State == Allowed
	}
	last, start, found := today, "", fromID == ""
	for _, x := range earlier { // newest first
		found = found || x.ID == fromID
		if !usable(x) {
			out.Skipped++
			continue
		}
		if d := day(x.CapturedAt); d == today || d != last {
			if d != today && last == today {
				start = x.ID
			}
			last = d
			out.Baselines = append(out.Baselines, Baseline{x.ID, x.CapturedAt})
		}
	}
	if !found {
		return ChangeView{}, fmt.Errorf("%w: 비교할 기록은 같은 계좌의 더 이른 기록이어야 합니다", ErrInvalid)
	}
	if fromID != "" {
		start = fromID
	} else if start == "" && len(out.Baselines) > 0 {
		start = out.Baselines[len(out.Baselines)-1].SnapshotID
	}

	b, err := s.view(ctx, to, nil)
	if err != nil {
		return ChangeView{}, err
	}
	if b.Gates.PeriodChange.State != Allowed {
		out.State, out.Reason = "withheld", "지금 기록: "+b.Gates.PeriodChange.Reason
		return out, nil
	}
	if start == "" {
		return out, nil
	}
	from, err := s.store.Snapshot(ctx, start)
	if err != nil {
		return ChangeView{}, err
	}
	a, err := s.view(ctx, from, nil)
	if err != nil {
		return ChangeView{}, err
	}
	out.From = &Baseline{from.ID, from.CapturedAt}
	if a.Gates.PeriodChange.State != Allowed {
		out.State, out.Reason = "withheld", "비교할 기록: "+a.Gates.PeriodChange.Reason
		return out, nil
	}
	c := analytics.ComputeChange(
		analytics.Side{Snapshot: from, Analytics: a.Analytics, Groups: a.Underlyings.Groups},
		analytics.Side{Snapshot: to, Analytics: b.Analytics, Groups: b.Underlyings.Groups},
	)
	out.State, out.Change = "compared", &c
	return out, nil
}
