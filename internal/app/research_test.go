package app

import (
	"context"
	"errors"
	"log/slog"
	"strings"
	"testing"
	"time"

	"github.com/shopspring/decimal"

	"github.com/1ncarnati0n/PBai_backEnd/internal/domain"
	"github.com/1ncarnati0n/PBai_backEnd/internal/marketdata/mock"
	"github.com/1ncarnati0n/PBai_backEnd/internal/storage/sqlite"
)

type fakeIndex struct {
	papers map[string]domain.Paper
	since  []time.Time
	err    error
}

func (x *fakeIndex) Recent(_ context.Context, since time.Time) ([]domain.Paper, error) {
	x.since = append(x.since, since)
	if x.err != nil {
		return nil, x.err
	}
	return []domain.Paper{x.papers["doi:10.1000/a"]}, nil
}

func (x *fakeIndex) Find(_ context.Context, id string) (domain.Paper, error) {
	if x.err != nil {
		return domain.Paper{}, x.err
	}
	p, ok := x.papers[id]
	if !ok {
		return p, domain.ErrNotFound
	}
	return p, nil
}

const quoteA = "Trend rules cut the worst loss by half in long samples."

func newResearch(t *testing.T) (*Research, *fakeIndex, *sqlite.Store) {
	t.Helper()
	x := &fakeIndex{papers: map[string]domain.Paper{
		"doi:10.1000/a":      {ID: "doi:10.1000/a", Title: "Trend Rules: A Long Look", Kind: "journal", Published: "2026-01-02", Abstract: "We look back. " + quoteA + " Costs matter."},
		"doi:10.1000/gone":   {ID: "doi:10.1000/gone", Title: "Withdrawn", Retracted: true, Abstract: quoteA},
		"isbn:9780306406157": {ID: "isbn:9780306406157", Title: "A Book on Trends", Kind: "book"},
	}}
	store := newStore(t)
	return NewResearch(store, x, NewBacktests(store, mock.New()), slog.New(slog.DiscardHandler)), x, store
}

func draft(id, title, quote string) Draft {
	return Draft{Name: "이름", Hypothesis: "까닭", Against: "반대", Rebalance: "yearly", TrendMonths: 10,
		Weights:   []domain.BacktestWeight{{Asset: domain.USStock, Pct: decimal.NewFromInt(100)}},
		Citations: []DraftCitation{{id, title, quote}}}
}

func TestCitationsAreLookedUp(t *testing.T) {
	s, x, _ := newResearch(t)
	if _, err := s.Refresh(ctx); err != nil {
		t.Fatal(err)
	}
	if _, err := s.Add(ctx, "978-0-306-40615-7", "평균보다 낮으면 파는 규칙이 큰 손실을 줄였다고 한다. 비용은 따로 본다."); err != nil {
		t.Fatal(err)
	}
	for name, tc := range map[string]struct {
		d    Draft
		want string // empty: passes
	}{
		"right":                           {draft("doi:10.1000/a", "Trend Rules: A Long Look", quoteA), ""},
		"link, no subtitle, other dashes": {draft("https://doi.org/10.1000/A", "Trend rules a long look", "Trend rules cut the worst loss by half - in long samples"), ""},
		"from the note":                   {draft("isbn:9780306406157", "A Book on Trends", "평균보다 낮으면 파는 규칙이 큰 손실을 줄였다고 한다"), ""},
		"no such paper":                   {draft("doi:10.1000/b", "Trend Rules: A Long Look", quoteA), "그런 자료가 없습니다"},
		"another's number":                {draft("doi:10.1000/a", "Value and Growth Around the World", quoteA), "제목이 다릅니다"},
		"withdrawn":                       {draft("doi:10.1000/gone", "Withdrawn", quoteA), "철회된"},
		"not in it":                       {draft("doi:10.1000/a", "Trend Rules: A Long Look", "Trend rules cut the worst loss by two thirds in long samples."), "초록에 없습니다"},
		"too short":                       {draft("doi:10.1000/a", "Trend Rules: A Long Look", "Costs matter."), "너무 짧습니다"},
		"no number":                       {draft("Trend Rules", "Trend Rules: A Long Look", quoteA), "번호가 아닙니다"},
		"no citation":                     {func() Draft { d := draft("", "", ""); d.Citations = nil; return d }(), "인용한 자료가 없습니다"},
		"weights": {func() Draft {
			d := draft("doi:10.1000/a", "Trend Rules: A Long Look", quoteA)
			d.Weights[0].Pct = decimal.NewFromInt(90)
			return d
		}(), "100%"},
	} {
		got, err := s.Check(ctx, []Draft{tc.d})
		if err != nil {
			t.Fatal(err)
		}
		if p := strings.Join(got[0].Problems, " / "); tc.want == "" && p != "" || !strings.Contains(p, tc.want) {
			t.Errorf("%s: %q", name, p)
		}
		if name == "from the note" && !got[0].Citations[0].FromNote {
			t.Error("a note passed for an abstract")
		}
	}
	// The index being down does not make a known paper unknown, nor an unknown one known.
	x.err = errors.New("down")
	got, err := s.Check(ctx, []Draft{draft("doi:10.1000/a", "Trend Rules: A Long Look", quoteA), draft("doi:10.1000/c", "Other", quoteA)})
	if err != nil || len(got[0].Problems) != 0 || !strings.Contains(strings.Join(got[1].Problems, ""), "확인하지 못했습니다") {
		t.Errorf("%v %+v", err, got)
	}
}

func TestOnlyACheckedCandidateCanBeRegistered(t *testing.T) {
	s, _, store := newResearch(t)
	if _, err := s.Refresh(ctx); err != nil {
		t.Fatal(err)
	}
	found, err := s.Check(ctx, []Draft{draft("doi:10.1000/a", "Trend Rules: A Long Look", quoteA), draft("doi:10.1000/b", "None", quoteA)})
	if err != nil {
		t.Fatal(err)
	}
	if err := store.AddAgentRun(ctx, domain.AgentRun{ID: "run", StartedAt: time.Now()}); err != nil {
		t.Fatal(err)
	}
	if err := s.Keep(ctx, "run", []string{"doi:10.1000/a"}, "", found); err != nil {
		t.Fatal(err)
	}
	if _, err := s.backtests.Refresh(ctx); err != nil {
		t.Fatal(err)
	}
	portfolio := NewPortfolio(mock.New(), store)
	principles := NewPrinciples(store, portfolio)
	strategies := NewStrategies(store, s.backtests, principles, NewAlerts(store, portfolio, NewTargets(store, portfolio, principles), principles, nil), mock.New())
	v, err := s.Get(ctx)
	if err != nil || len(v.Candidates) != 2 || v.Unread != 0 {
		t.Fatalf("%v %+v", err, v)
	}
	for _, c := range v.Candidates {
		_, err := strategies.Register(ctx, domain.StrategyCard{Name: c.Name, Hypothesis: c.Hypothesis, Reason: "performance", Spec: c.Spec, MaxDrawdownPct: decimal.NewFromInt(90), MaxLagPct: decimal.NewFromInt(9), CandidateID: c.ID})
		if ok := len(c.Problems) == 0; ok != (err == nil) || !ok && !errors.Is(err, ErrInvalid) {
			t.Errorf("%v: %v", c.Problems, err)
		}
	}
	if v, err = s.Get(ctx); err != nil || (v.Candidates[0].StrategyID == "") == (v.Candidates[1].StrategyID == "") {
		t.Errorf("%v %+v", err, v.Candidates)
	}
	if got, err := s.Check(ctx, []Draft{draft("doi:10.1000/a", "Trend Rules: A Long Look", quoteA)}); err != nil || !strings.Contains(strings.Join(got[0].Problems, ""), "이미 적어 둔") {
		t.Errorf("%v %+v", err, got)
	}
}

func TestLooksWeeklyAndSoonerAfterAFailure(t *testing.T) {
	s, x, _ := newResearch(t)
	now := time.Date(2026, 12, 1, 0, 0, 0, 0, time.UTC)
	s.now = func() time.Time { return now }
	look := func(after time.Duration, times int) {
		t.Helper()
		now = now.Add(after)
		_ = s.Advance(ctx)
		if len(x.since) != times {
			t.Errorf("%s: %d looks, want %d", now, len(x.since), times)
		}
	}
	look(0, 1)
	first := now
	look(6*24*time.Hour, 1)
	x.err = errors.New("down")
	look(24*time.Hour, 2)
	if v, err := s.Get(ctx); err != nil || v.Notice == "" {
		t.Errorf("%v %+v", err, v)
	}
	look(time.Hour, 2)
	x.err = nil
	look(6*time.Hour, 3)
	// From the last look that worked, not from the failed one.
	if want := first.Add(-researchOverlap); !x.since[2].Equal(want) {
		t.Errorf("since %s, want %s", x.since[2], want)
	}
}

func TestPaperID(t *testing.T) {
	for in, want := range map[string]string{
		"https://doi.org/10.1111/jofi.12365": "doi:10.1111/jofi.12365",
		"DOI: 10.1111/JOFI.12365.":           "doi:10.1111/jofi.12365",
		"10.48550/arXiv.2310.01798":          "arxiv:2310.01798",
		"https://arxiv.org/abs/2310.01798v2": "arxiv:2310.01798",
		"arXiv:2310.01798":                   "arxiv:2310.01798",
		"2310.01798":                         "arxiv:2310.01798",
		"0-306-40615-2":                      "isbn:9780306406157",
		"ISBN 978-0-306-40615-7":             "isbn:9780306406157",
		"978-0-306-40615-8":                  "", // wrong last digit
		"Kahneman 2011":                      "",
		"":                                   "",
	} {
		if got := paperID(in); got != want {
			t.Errorf("%q: %q, want %q", in, got, want)
		}
	}
}
