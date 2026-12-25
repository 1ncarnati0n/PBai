package app

import (
	"math"
	"slices"
	"strings"
	"testing"
	"time"

	"github.com/1ncarnati0n/PBai_backEnd/internal/marketdata/mock"
)

func newLearning(t *testing.T) (*Learning, *time.Time) {
	t.Helper()
	store := newStore(t)
	p := NewPortfolio(mock.New(), store)
	r := NewPrinciples(store, p)
	s := NewLearning(store, p, r, NewRisk(NewLedger(mock.New(), p, NewSecurities(mock.New(), mock.New(), store))), NewBacktests(store, mock.New()))
	now := time.Date(2026, 12, 25, 3, 0, 0, 0, time.UTC)
	s.now = func() time.Time { return now }
	return s, &now
}

// The right answers, worked out by hand and not by the code under test.
func TestLessonAnswers(t *testing.T) {
	for _, tc := range []struct {
		id     string
		x      []float64
		answer float64
	}{
		{"drawdown", []float64{20}, 25},
		{"drawdown", []float64{60}, 150},
		{"loss", []float64{70, 40}, 28},
		{"currency", []float64{40}, -4},
		{"leverage", []float64{10}, -4},
		{"cost", []float64{6, 1, 30}, 24.8}, // 4.3219 against 5.7435 is 24.75
		{"tries", []float64{5}, 22.6},
		{"timing", []float64{20}, -12},
	} {
		l, err := findLesson(tc.id)
		if err != nil {
			t.Fatal(err)
		}
		q, right, ok := build(l, tc.x)
		if !ok || math.Abs(q.choices[right]-tc.answer) > 0.05 {
			t.Errorf("%s %v: %v %+v", tc.id, tc.x, ok, q)
		}
		if !strings.Contains(q.working, percent(math.Abs(tc.answer))) {
			t.Errorf("%s: the working does not reach %v: %s", tc.id, tc.answer, q.working)
		}
	}
	for _, l := range lessons {
		for _, x := range l.examples {
			if q, right, ok := build(l, x); !ok || right < 0 || len(q.choices) != 4 || strings.Contains(q.prompt+q.working, "%!") {
				t.Errorf("%s %v: %v %+v", l.id, x, ok, q)
			}
		}
	}
}

func TestLearningCountsOnlyUnhelpedDays(t *testing.T) {
	s, now := newLearning(t)
	pick := func(want bool) LessonView {
		t.Helper()
		v, err := s.Get(ctx, "", "leverage")
		if err != nil {
			t.Fatal(err)
		}
		l, _ := findLesson("leverage")
		x, _ := parseKey(v.Question.Key, 1)
		_, right, _ := build(l, x)
		if !want {
			right = (right + 1) % 4
		}
		if v, err = s.Answer(ctx, "", "leverage", v.Question.Key, right); err != nil || v.Result.Right != want {
			t.Fatalf("%v %+v", err, v.Result)
		}
		return v
	}
	v, err := s.Read(ctx, "", "leverage")
	if err != nil || v.State != "learning" || v.Text == "" || !v.Helped {
		t.Fatalf("%v %+v", err, v)
	}
	if v = pick(true); !v.Result.Helped || v.RightDays != 0 || v.NextDate != "2026-12-26" {
		t.Errorf("an answer after reading counted: %+v", v.LessonStanding)
	}
	*now = now.AddDate(0, 0, 1)
	if v = pick(true); v.Result.Helped || v.RightDays != 1 || v.State != "learning" || v.NextDate != "2027-01-02" || v.Text != "" {
		t.Errorf("%+v", v)
	}
	if v = pick(true); !v.Result.Helped || v.RightDays != 1 {
		t.Errorf("a second answer on one day counted: %+v", v.LessonStanding)
	}
	*now = now.AddDate(0, 0, 7)
	if v = pick(true); v.State != "known" || v.RightDays != 2 || v.Due {
		t.Errorf("%+v", v.LessonStanding)
	}
	*now = now.AddDate(0, 0, 40)
	if l, err := s.List(ctx); err != nil || !l.Topics[slices.Index(LessonIDs(), "leverage")].Due {
		t.Errorf("%v %+v", err, l)
	}
	if v = pick(false); v.State != "learning" {
		t.Errorf("known after a wrong answer: %+v", v.LessonStanding)
	}
	*now = now.AddDate(0, 0, 1)
	if err := s.Asked(ctx, "leverage"); err != nil {
		t.Fatal(err)
	}
	if v = pick(true); !v.Result.Helped || v.State != "learning" {
		t.Errorf("an answer after asking the agent counted: %+v", v.LessonStanding)
	}
}

func TestLessonsUseTheAccount(t *testing.T) {
	s, _ := newLearning(t)
	if err := s.portfolio.RegisterAccounts(ctx); err != nil {
		t.Fatal(err)
	}
	accounts, _ := s.portfolio.Accounts(ctx)
	p, err := s.portfolio.Capture(ctx, accounts[0].ID)
	if err != nil {
		t.Fatal(err)
	}
	v, err := s.Get(ctx, accounts[0].ID, "currency")
	if err != nil || !v.Question.Own || !strings.Contains(v.Question.Prompt, percent(p.CurrencyExposure.USDEffectivePct.InexactFloat64())) {
		t.Errorf("%v %+v", err, v.Question)
	}
	if v, err = s.Get(ctx, accounts[0].ID, "drawdown"); err != nil || v.Question.Own { // one day on record
		t.Errorf("%v %+v", err, v.Question)
	}
	if _, err := s.Answer(ctx, "", "currency", "NaN", 0); err == nil {
		t.Error("a key that makes no question was marked")
	}
}
