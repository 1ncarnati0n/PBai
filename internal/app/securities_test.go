package app

import (
	"context"
	"errors"
	"strings"
	"testing"
	"testing/synctest"
	"time"

	"github.com/1ncarnati0n/PBai_backEnd/internal/domain"
	"github.com/1ncarnati0n/PBai_backEnd/internal/marketdata"
)

type listed struct {
	all   []domain.Security
	err   error
	reads int
	wait  time.Duration
}

func (l *listed) Securities(context.Context) ([]domain.Security, error) {
	l.reads++
	time.Sleep(l.wait)
	return l.all, l.err
}

func sec(m domain.Market, code, name, kind string) domain.Security {
	return domain.Security{Market: m, Code: code, Name: name, Exchange: "X", Kind: kind}
}

func TestSearchRanking(t *testing.T) {
	kr, us := domain.MarketKR, domain.MarketUS
	s := NewSecurities(&listed{all: []domain.Security{
		sec(kr, "360750", "TIGER 미국S&P500", "ETF"),
		sec(kr, "005935", "삼성전자우", "STOCK"),
		sec(kr, "102110", "삼성 레버리지", "ETN"),
		sec(kr, "005930", "삼성전자", "STOCK"),
		sec(kr, "0101N0", "국내", "ETF"),
		sec(us, "AA", "알코아", "STOCK"),
		sec(us, "A", "애질런트", "STOCK"),
		sec(us, "BAC", "뱅크오브아메리카", "STOCK"),
	}}, nil, newStore(t))
	for q, want := range map[string][]string{
		"삼성":       {"005930", "005935", "102110"}, // stocks first, shorter first
		"a":        {"A", "AA"},                    // the exact code, then the prefix; not BAC
		"미국 s&p":   {"360750"},                     // spaces and case do not matter
		"0101n0":   {"0101N0"},
		"전자":       {"005930", "005935"},
		"none":     {},
		"   ":      {},
		"100%_오류'": {},
	} {
		r, err := s.Search(ctx, q)
		if err != nil || r.Matches == nil || r.Total != len(want) || len(r.Matches) != len(want) {
			t.Errorf("%q = %+v, %v", q, r, err)
			continue
		}
		for i, m := range r.Matches {
			if m.Code != want[i] {
				t.Errorf("%q[%d] = %s, want %s", q, i, m.Code, want[i])
			}
		}
	}
}

func TestSearchIsCapped(t *testing.T) {
	var all []domain.Security
	for i := range 30 {
		all = append(all, sec(domain.MarketUS, "Z"+string(rune('A'+i%26))+string(rune('A'+i/26)), "n", "STOCK"))
	}
	r, err := NewSecurities(&listed{all: all}, nil, newStore(t)).Search(ctx, "z")
	if err != nil || len(r.Matches) != searchLimit || r.Total != 30 {
		t.Errorf("%d of %d, %v", len(r.Matches), r.Total, err)
	}
}

// The listing is downloaded once, served while old, and kept when a refresh fails.
func TestListingIsKept(t *testing.T) {
	store := newStore(t)
	synctest.Test(t, func(t *testing.T) {
		l := &listed{err: marketdata.ErrUpstream, wait: time.Second}
		s := NewSecurities(l, nil, store)
		find := func(q string) int {
			t.Helper()
			r, err := s.Search(ctx, q)
			if err != nil {
				t.Fatal(err)
			}
			return r.Total
		}
		if _, err := s.Search(ctx, "OLD"); !errors.Is(err, ErrUpstream) {
			t.Fatalf("first download failed: %v", err)
		}
		l.err, l.all = nil, []domain.Security{sec(domain.MarketUS, "OLD", "old", "STOCK")}
		go s.Warm(ctx)
		if find("OLD") != 1 || find("OLD") != 1 || l.reads != 2 {
			t.Fatalf("%d reads, want one shared retry", l.reads)
		}

		time.Sleep(directoryAge)
		l.err = marketdata.ErrUpstream
		start := time.Now()
		if find("OLD") != 1 || time.Since(start) != 0 {
			t.Error("an old listing must answer at once")
		}
		time.Sleep(2 * time.Second)
		if find("OLD") != 1 || l.reads != 3 {
			t.Errorf("%d reads: a failed refresh must keep the listing and wait", l.reads)
		}

		l.err, l.all = nil, []domain.Security{sec(domain.MarketUS, "NEW", "new", "STOCK")}
		time.Sleep(directoryRetry)
		find("OLD")
		time.Sleep(2 * time.Second)
		if find("NEW") != 1 || find("OLD") != 0 {
			t.Error("the refreshed listing is not in use")
		}
	})
}

func TestWatchlist(t *testing.T) {
	l := &listed{all: []domain.Security{sec(domain.MarketUS, "SPY", "S&P", "ETF"), sec(domain.MarketKR, "0101N0", "국내", "ETF")}}
	s := NewSecurities(l, nil, newStore(t))
	now := time.Date(2026, 12, 22, 0, 0, 0, 0, time.UTC)
	s.now = func() time.Time { now = now.Add(time.Second); return now }
	add := func(m domain.Market, code string) {
		t.Helper()
		if err := s.Watch(ctx, m, code); err != nil {
			t.Fatal(err)
		}
	}
	add(domain.MarketUS, "spy")
	add(domain.MarketKR, "0101n0")
	add(domain.MarketUS, "SPY") // again: keeps its place
	got, err := s.Watchlist(ctx)
	if err != nil || len(got) != 2 || got[0].Code != "SPY" || got[0].Name != "S&P" || got[1].Code != "0101N0" {
		t.Fatalf("watchlist = %+v, %v", got, err)
	}
	if err := s.Watch(ctx, domain.MarketKR, "SPY"); !errors.Is(err, ErrUnknownSymbol) {
		t.Errorf("wrong market: %v", err)
	}
	if err := s.Unwatch(ctx, domain.MarketUS, "spy"); err != nil {
		t.Fatal(err)
	}
	if err := s.Unwatch(ctx, domain.MarketUS, "SPY"); !errors.Is(err, ErrNotFound) {
		t.Errorf("removing twice: %v", err)
	}
	// Without a provider the list can still be read.
	if got, err := NewSecurities(nil, nil, s.store).Watchlist(ctx); err != nil || len(got) != 1 {
		t.Errorf("offline: %+v, %v", got, err)
	}
}

func TestArrangeWatchlist(t *testing.T) {
	l := &listed{all: []domain.Security{sec(domain.MarketUS, "A", "a", "STOCK"), sec(domain.MarketUS, "B", "b", "STOCK"), sec(domain.MarketUS, "C", "c", "STOCK")}}
	s := NewSecurities(l, nil, newStore(t))
	codes := func() string {
		items, err := s.Watchlist(ctx)
		if err != nil {
			t.Fatal(err)
		}
		out := ""
		for _, w := range items {
			out += w.Code + w.Group
		}
		return out
	}
	key := func(code string) domain.WatchPlace {
		return domain.WatchPlace{WatchKey: domain.WatchKey{Market: domain.MarketUS, Code: code}}
	}
	in := func(code, group string) domain.WatchPlace { p := key(code); p.Group = group; return p }
	for _, c := range []string{"A", "B"} {
		if err := s.Watch(ctx, domain.MarketUS, c); err != nil {
			t.Fatal(err)
		}
	}
	if err := s.Arrange(ctx, nil, []domain.WatchPlace{key("b"), key("a")}); err != nil || codes() != "BA" {
		t.Fatalf("reordered = %s, %v", codes(), err)
	}
	if err := s.Watch(ctx, domain.MarketUS, "C"); err != nil || codes() != "BAC" {
		t.Errorf("a new item: %s, %v", codes(), err)
	}
	for _, bad := range [][]domain.WatchPlace{{}, {key("A"), key("B")}, {key("A"), key("B"), key("B")}, {key("A"), key("B"), key("C"), key("D")}} {
		if err := s.Arrange(ctx, []string{"x"}, bad); !errors.Is(err, domain.ErrStaleOrder) || codes() != "BAC" {
			t.Errorf("%v: %v, now %s", bad, err, codes())
		}
	}
	groups := func() string {
		g, err := s.WatchGroups(ctx)
		if err != nil {
			t.Fatal(err)
		}
		return strings.Join(g, ",")
	}
	if groups() != "" {
		t.Errorf("a refused arrangement left groups %s", groups())
	}
	// An empty group stays; adding an item again keeps its group.
	if err := s.Arrange(ctx, []string{"y", "x"}, []domain.WatchPlace{key("C"), in("A", "x"), key("B")}); err != nil || codes() != "CAxB" || groups() != "y,x" {
		t.Errorf("grouped = %s in %s, %v", codes(), groups(), err)
	}
	if err := s.Watch(ctx, domain.MarketUS, "A"); err != nil || codes() != "CAxB" {
		t.Errorf("added again: %s, %v", codes(), err)
	}
	all := []domain.WatchPlace{key("C"), key("A"), key("B")}
	for name, err := range map[string]error{
		"unknown group": s.Arrange(ctx, []string{"x"}, []domain.WatchPlace{key("C"), in("A", "y"), key("B")}),
		"twice":         s.Arrange(ctx, []string{"x", "x"}, all),
		"blank":         s.Arrange(ctx, []string{" "}, all),
		"long":          s.Arrange(ctx, []string{strings.Repeat("가", 31)}, all),
	} {
		if !errors.Is(err, ErrInvalid) || codes() != "CAxB" {
			t.Errorf("%s: %v, now %s", name, err, codes())
		}
	}
}
