package app

import (
	"context"
	"errors"
	"reflect"
	"testing"

	"github.com/shopspring/decimal"

	"github.com/1ncarnati0n/PBai_backEnd/internal/domain"
	"github.com/1ncarnati0n/PBai_backEnd/internal/marketdata/mock"
)

type published struct{ change func([]domain.HistorySet) }

func (p *published) History(ctx context.Context) ([]domain.HistorySet, error) {
	sets, err := mock.New().History(ctx)
	if p.change != nil {
		p.change(sets)
	}
	return sets, err
}

func got[T any](v T, err error) T {
	if err != nil {
		panic(err)
	}
	return v
}

func newBacktests(t *testing.T) (*Backtests, *published) {
	t.Helper()
	p := &published{}
	b := NewBacktests(newStore(t), p)
	if _, err := b.Refresh(ctx); err != nil {
		t.Fatal(err)
	}
	return b, p
}

func defaults(t *testing.T, b *Backtests) domain.BacktestSpec {
	t.Helper()
	return got(b.Data(ctx)).Defaults
}

func TestEveryAttemptIsKept(t *testing.T) {
	b, p := newBacktests(t)
	spec := defaults(t, b)
	first, err := b.Run(ctx, spec)
	if err != nil {
		t.Fatal(err)
	}
	if first.Tries != 1 || !first.Mock || first.ConfidencePct == nil || len(first.Runs) != 4 || len(first.Dates) != len(first.Runs[0].Values) || first.Months != len(first.Dates)-1 {
		t.Fatalf("%+v", first.BacktestSummary)
	}
	if !first.Runs[0].Values[0].Equal(decimal.NewFromInt(100)) {
		t.Errorf("starts at %s", first.Runs[0].Values[0])
	}

	// The same test written another way is not another try.
	same := spec
	same.Weights = []domain.BacktestWeight{{Asset: domain.USBond, Pct: decimal.RequireFromString("40.00")}, {Asset: domain.USStock, Pct: decimal.RequireFromString("60.0")}, {Asset: domain.USBill, Pct: decimal.Zero}}
	again, err := b.Run(ctx, same)
	if err != nil || again.Tries != 1 || !reflect.DeepEqual(again.Runs, first.Runs) {
		t.Errorf("tries %d, %v", again.Tries, err)
	}
	for n := range 5 {
		spec.TrendMonths = 6 + n
		if _, err := b.Run(ctx, spec); err != nil {
			t.Fatal(err)
		}
	}
	list, err := b.List(ctx)
	if err != nil || len(list.Items) != 7 || list.Tries != 6 || list.Items[6].ID != first.ID {
		t.Fatalf("%d items, %d tries, %v", len(list.Items), list.Tries, err)
	}

	// Newer data and more tries: the figures stay as they came out, the confidence does not.
	p.change = func(s []domain.HistorySet) { s[0].Points[50].Value += 5 }
	if _, err := b.Refresh(ctx); err != nil {
		t.Fatal(err)
	}
	later, err := b.Get(ctx, first.ID)
	if err != nil || !reflect.DeepEqual(later.Runs, first.Runs) || later.Sources[0].SetID != first.Sources[0].SetID {
		t.Errorf("an old result changed: %v", err)
	}
	if !later.ConfidencePct.LessThan(*first.ConfidencePct) {
		t.Errorf("confidence %s after one try, %s after six", first.ConfidencePct, later.ConfidencePct)
	}
}

func TestOnlyChangedHistoryIsStored(t *testing.T) {
	b, p := newBacktests(t)
	before := got(b.Data(ctx)).Sources
	if after := got(b.Refresh(ctx)).Sources; !reflect.DeepEqual(before, after) {
		t.Error("the same data was stored again")
	}
	p.change = func(s []domain.HistorySet) { s[4].Points = s[4].Points[:5000] }
	if _, err := b.Refresh(ctx); !errors.Is(err, ErrHistory) {
		t.Errorf("a cut-off file: %v", err)
	}
	if after := got(b.Data(ctx)).Sources; !reflect.DeepEqual(before, after) {
		t.Error("a cut-off file was stored")
	}
}

func TestComparedWithWhatIsDifferent(t *testing.T) {
	b, _ := newBacktests(t)
	spec := defaults(t, b)
	spec.Weights = []domain.BacktestWeight{{Asset: domain.USStock, Pct: decimal.NewFromInt(100)}}
	v, err := b.Run(ctx, spec)
	if err != nil || len(v.Runs) != 1 || v.ConfidencePct != nil {
		t.Fatalf("stocks alone have nothing to be compared with: %d runs, %v", len(v.Runs), err)
	}
	spec.TrendMonths = 10
	v, err = b.Run(ctx, spec)
	if err != nil || len(v.Runs) != 2 || v.Runs[1].ID != "left_alone" || v.ConfidencePct == nil {
		t.Fatalf("%d runs, %v", len(v.Runs), err)
	}
	if f := v.Runs[0]; !f.AfterTax.CAGRPct.LessThan(f.BeforeTax.CAGRPct) {
		t.Errorf("%s%% after tax, %s%% before", f.AfterTax.CAGRPct, f.BeforeTax.CAGRPct)
	}
}

func TestBadSpecs(t *testing.T) {
	b, _ := newBacktests(t)
	for name, change := range map[string]func(*domain.BacktestSpec){
		"not 100": func(s *domain.BacktestSpec) { s.Weights = s.Weights[:1] },
		"twice":   func(s *domain.BacktestSpec) { s.Weights[1].Asset = s.Weights[0].Asset },
		"negative": func(s *domain.BacktestSpec) {
			s.Weights[0].Pct, s.Weights[1].Pct = decimal.NewFromInt(150), decimal.NewFromInt(-50)
		},
		"unknown asset":     func(s *domain.BacktestSpec) { s.Weights[0].Asset = "gold" },
		"one month trend":   func(s *domain.BacktestSpec) { s.TrendMonths = 1 },
		"too early":         func(s *domain.BacktestSpec) { s.From = "1999-01" },
		"trend too early":   func(s *domain.BacktestSpec) { s.From, s.TrendMonths = "2000-05", 10 },
		"too late":          func(s *domain.BacktestSpec) { s.To = "2030-01" },
		"short":             func(s *domain.BacktestSpec) { s.From, s.To = "2010-01", "2011-06" },
		"backwards":         func(s *domain.BacktestSpec) { s.From, s.To = "2012-01", "2010-06" },
		"free money":        func(s *domain.BacktestSpec) { s.CostPct = decimal.NewFromInt(-1) },
		"nothing to put in": func(s *domain.BacktestSpec) { s.StartKRW = decimal.Zero },
	} {
		spec := defaults(t, b)
		change(&spec)
		if _, err := b.Run(ctx, spec); !errors.Is(err, ErrInvalid) {
			t.Errorf("%s: %v", name, err)
		}
	}
	if v := got(b.List(ctx)); len(v.Items) != 0 {
		t.Error("a refused spec was kept as an attempt")
	}
	spec := defaults(t, b)
	spec.From, spec.To = "2010-01", "2012-12"
	if v, err := b.Run(ctx, spec); err != nil || v.Months != 36 || v.From != "2009-12-31" || v.To != "2012-12-31" {
		t.Errorf("%s..%s, %d months, %v", v.From, v.To, v.Months, err)
	}
	empty := NewBacktests(newStore(t), &published{})
	if _, err := empty.Run(ctx, spec); !errors.Is(err, ErrInvalid) {
		t.Errorf("without data: %v", err)
	}
	if v, err := empty.Data(ctx); err != nil || len(v.Assets) != 0 || len(v.Defaults.Weights) == 0 {
		t.Errorf("without data: %+v, %v", v, err)
	}
}
