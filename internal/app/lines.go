package app

import (
	"context"
	"errors"
	"fmt"
	"slices"
	"time"

	"github.com/google/uuid"

	"github.com/1ncarnati0n/PBai_backEnd/internal/classify"
	"github.com/1ncarnati0n/PBai_backEnd/internal/domain"
)

// MaxLines keeps one chart readable and a broken client from filling the store.
const MaxLines = 50

// LineStore keeps drawn lines. Moving or deleting an absent one is ErrNotFound.
type LineStore interface {
	SaveChartLine(ctx context.Context, l domain.ChartLine) error
	DeleteChartLine(ctx context.Context, m domain.Market, code, id string) error
	ChartLines(ctx context.Context, m domain.Market, code string) ([]domain.ChartLine, error)
	BarSet(ctx context.Context, id string) (domain.BarSet, error)
	LatestBarSet(ctx context.Context, m domain.Market, code string) (domain.BarSet, error)
}

// Lines are what the user drew on charts.
type Lines struct {
	store LineStore
	now   func() time.Time
	newID func() string
}

func NewLines(s LineStore) *Lines {
	return &Lines{store: s, now: time.Now, newID: func() string { return uuid.Must(uuid.NewV7()).String() }}
}

// List returns a security's lines on the price scale of its newest bars. A
// split rewrites the adjusted past, so a line is moved by as much as the close
// it was saved with; what is stored stays as drawn.
func (s *Lines) List(ctx context.Context, m domain.Market, code string) ([]domain.ChartLine, error) {
	k := classify.KeyOf(m, code)
	lines, err := s.store.ChartLines(ctx, k.Market, k.Code)
	if err != nil || len(lines) == 0 {
		return lines, err
	}
	set, err := s.store.LatestBarSet(ctx, k.Market, k.Code)
	if errors.Is(err, ErrNotFound) {
		return lines, nil
	}
	if err != nil {
		return nil, err
	}
	for _, l := range lines {
		// shortcut: a line whose reference day has left the stored bars (about four years) is no longer moved.
		i := slices.IndexFunc(set.Bars, func(b domain.Bar) bool { return b.Date == l.RefDate })
		if i < 0 || set.Bars[i].Close.Equal(l.RefClose) {
			continue
		}
		for j := range l.Points {
			l.Points[j].Price = l.Points[j].Price.Mul(set.Bars[i].Close).DivRound(l.RefClose, 4)
		}
	}
	return lines, nil
}

// Save adds a line when id is empty, else moves that one. barSetID names the
// bars it was drawn on, whose prices it is measured in.
func (s *Lines) Save(ctx context.Context, m domain.Market, code, id, barSetID string, kind domain.LineKind, points []domain.LinePoint) error {
	k := classify.KeyOf(m, code)
	set, err := s.store.BarSet(ctx, barSetID)
	if errors.Is(err, ErrNotFound) || err == nil && (set.Market != k.Market || set.Code != k.Code) {
		return fmt.Errorf("%w: 이 종목의 일봉 묶음이 아닙니다", ErrInvalid)
	}
	if err != nil {
		return err
	}
	unfinished, err := set.LastUnfinished()
	if err != nil {
		return fmt.Errorf("bar set %s: %w", set.ID, err)
	}
	// An unfinished close can still move by itself, so it cannot tell a split.
	ref := len(set.Bars) - 1
	if unfinished {
		ref--
	}
	if ref < 0 {
		return fmt.Errorf("%w: 끝난 거래일이 없습니다", ErrInvalid)
	}
	want := map[domain.LineKind]int{domain.LineHorizontal: 1, domain.LineTrend: 2}[kind]
	if want == 0 || len(points) != want {
		return fmt.Errorf("%w: 수평선은 점 하나, 추세선은 점 둘이 필요합니다", ErrInvalid)
	}
	for i, p := range points {
		if _, err := time.Parse(time.DateOnly, p.Date); err != nil || p.Date > set.Bars[len(set.Bars)-1].Date {
			return fmt.Errorf("%w: 날짜 %q은(는) 차트에 없습니다", ErrInvalid, p.Date)
		}
		if !p.Price.IsPositive() {
			return fmt.Errorf("%w: 가격은 0보다 커야 합니다", ErrInvalid)
		}
		if i > 0 && p.Date <= points[i-1].Date {
			return fmt.Errorf("%w: 추세선의 두 점은 날짜가 달라야 하고 앞선 날이 먼저입니다", ErrInvalid)
		}
	}
	l := domain.ChartLine{ID: id, Market: k.Market, Code: k.Code, Kind: kind, Points: points, RefDate: set.Bars[ref].Date, RefClose: set.Bars[ref].Close, CreatedAt: s.now().UTC()}
	lines, err := s.store.ChartLines(ctx, k.Market, k.Code)
	if err != nil {
		return err
	}
	if id == "" {
		if len(lines) >= MaxLines {
			return fmt.Errorf("%w: 선은 한 종목에 %d개까지입니다", ErrInvalid, MaxLines)
		}
		l.ID = s.newID()
	} else if !slices.ContainsFunc(lines, func(x domain.ChartLine) bool { return x.ID == id && x.Kind == kind }) {
		return ErrNotFound
	}
	return s.store.SaveChartLine(ctx, l)
}

func (s *Lines) Delete(ctx context.Context, m domain.Market, code, id string) error {
	k := classify.KeyOf(m, code)
	return s.store.DeleteChartLine(ctx, k.Market, k.Code, id)
}
