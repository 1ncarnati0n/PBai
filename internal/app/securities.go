package app

import (
	"cmp"
	"context"
	"fmt"
	"log/slog"
	"slices"
	"strings"
	"sync"
	"time"
	"unicode"
	"unicode/utf8"

	"golang.org/x/sync/singleflight"

	"github.com/1ncarnati0n/PBai_backEnd/internal/classify"
	"github.com/1ncarnati0n/PBai_backEnd/internal/domain"
	"github.com/1ncarnati0n/PBai_backEnd/internal/marketdata"
)

const (
	// directoryAge is when the listing is downloaded again; Toss updates it daily.
	directoryAge = 24 * time.Hour
	// directoryRetry spaces attempts while a stale listing cannot be replaced.
	directoryRetry   = 5 * time.Minute
	directoryTimeout = time.Minute
	searchLimit      = 20
	maxWatchGroups   = 20
	maxGroupName     = 30
)

// WatchStore keeps the watchlist. Removing an absent item is ErrNotFound.
type WatchStore interface {
	AddWatch(ctx context.Context, w domain.WatchItem) error
	RemoveWatch(ctx context.Context, m domain.Market, code string) error
	Watchlist(ctx context.Context) ([]domain.WatchItem, error)
	WatchGroups(ctx context.Context) ([]string, error)
	// ArrangeWatch refuses with ErrStaleOrder unless order names every item once.
	ArrangeWatch(ctx context.Context, groups []string, order []domain.WatchPlace) error
}

type SecurityMatch struct {
	Market   domain.Market `json:"market" enum:"KR,US"`
	Code     string        `json:"code"`
	Name     string        `json:"name"`
	Exchange string        `json:"exchange" doc:"KOSPI, KOSDAQ, NYSE, NASDAQ, AMEX and the like"`
	Kind     string        `json:"kind" doc:"STOCK, ETF, ETN, REIT and the like, as the provider names it"`
}

type SearchResult struct {
	Matches []SecurityMatch `json:"matches" doc:"Best first, at most 20"`
	Total   int             `json:"total" doc:"How many matched in all"`
}

type entry struct {
	domain.Security
	name string // folded for matching
}

// Securities searches the provider's listing and keeps the watchlist.
type Securities struct {
	dir      marketdata.Directory
	quotes   marketdata.QuoteReader
	store    WatchStore
	now      func() time.Time
	download singleflight.Group
	quoting  singleflight.Group

	mu     sync.Mutex
	listed []entry
	next   time.Time // when to download again
}

// NewSecurities accepts nil providers: the watchlist stays readable, searches and quotes return ErrUnavailable.
func NewSecurities(d marketdata.Directory, q marketdata.QuoteReader, s WatchStore) *Securities {
	return &Securities{dir: d, quotes: q, store: s, now: time.Now}
}

// Warm downloads the listing ahead of the first search.
func (s *Securities) Warm(ctx context.Context) error {
	_, err := s.entries(ctx)
	return err
}

// fold makes "미국 S&P" and "미국s&p" match.
func fold(v string) string {
	return strings.Map(func(r rune) rune {
		if unicode.IsSpace(r) {
			return -1
		}
		return unicode.ToUpper(r)
	}, v)
}

// Search ranks an exact code first, then code prefix, name prefix and name
// part. Within a rank stocks precede funds and shorter names come first.
func (s *Securities) Search(ctx context.Context, query string) (SearchResult, error) {
	out := SearchResult{Matches: []SecurityMatch{}}
	q := fold(query)
	if q == "" {
		return out, nil
	}
	all, err := s.entries(ctx)
	if err != nil {
		return out, err
	}
	type hit struct {
		entry
		rank, fund, length int
	}
	var hits []hit
	for _, e := range all {
		h := hit{entry: e, length: utf8.RuneCountInString(e.name)}
		switch {
		case e.Code == q:
			h.rank = 0
		case strings.HasPrefix(e.Code, q):
			h.rank = 1
		case strings.HasPrefix(e.name, q):
			h.rank = 2
		case strings.Contains(e.name, q):
			h.rank = 3
		default:
			continue
		}
		if e.Kind != "STOCK" {
			h.fund = 1
		}
		hits = append(hits, h)
	}
	slices.SortFunc(hits, func(a, b hit) int {
		return cmp.Or(a.rank-b.rank, a.fund-b.fund, a.length-b.length, cmp.Compare(a.name, b.name), cmp.Compare(a.Code, b.Code), cmp.Compare(a.Market, b.Market))
	})
	out.Total = len(hits)
	for _, h := range hits[:min(len(hits), searchLimit)] {
		out.Matches = append(out.Matches, SecurityMatch{Market: h.Market, Code: h.Code, Name: h.Name, Exchange: h.Exchange, Kind: h.Kind})
	}
	return out, nil
}

func (s *Securities) Watchlist(ctx context.Context) ([]domain.WatchItem, error) {
	return s.store.Watchlist(ctx)
}

// Watch adds a listed security under its listed name. Adding it twice keeps its place.
func (s *Securities) Watch(ctx context.Context, m domain.Market, code string) error {
	k := classify.KeyOf(m, code)
	all, err := s.entries(ctx)
	if err != nil {
		return err
	}
	i := slices.IndexFunc(all, func(e entry) bool { return e.Market == k.Market && e.Code == k.Code })
	if i < 0 {
		return ErrUnknownSymbol
	}
	return s.store.AddWatch(ctx, domain.WatchItem{Market: k.Market, Code: k.Code, Name: all[i].Name, AddedAt: s.now()})
}

func (s *Securities) Unwatch(ctx context.Context, m domain.Market, code string) error {
	k := classify.KeyOf(m, code)
	return s.store.RemoveWatch(ctx, k.Market, k.Code)
}

func (s *Securities) WatchGroups(ctx context.Context) ([]string, error) {
	return s.store.WatchGroups(ctx)
}

// Arrange replaces the groups and puts every item in its place, all or
// nothing. A new, renamed or deleted group is just another arrangement.
func (s *Securities) Arrange(ctx context.Context, groups []string, order []domain.WatchPlace) error {
	if len(groups) > maxWatchGroups {
		return fmt.Errorf("%w: 묶음은 %d개까지입니다", ErrInvalid, maxWatchGroups)
	}
	for i, name := range groups {
		if name == "" || name != strings.TrimSpace(name) || utf8.RuneCountInString(name) > maxGroupName {
			return fmt.Errorf("%w: 묶음 이름은 앞뒤 공백 없이 1~%d자여야 합니다", ErrInvalid, maxGroupName)
		}
		if slices.Contains(groups[:i], name) {
			return fmt.Errorf("%w: 묶음 이름 %q이(가) 두 번 들어 있습니다", ErrInvalid, name)
		}
	}
	for i, w := range order {
		if w.Group != "" && !slices.Contains(groups, w.Group) {
			return fmt.Errorf("%w: 묶음 %q이(가) 목록에 없습니다", ErrInvalid, w.Group)
		}
		k := classify.KeyOf(w.Market, w.Code)
		order[i].WatchKey = domain.WatchKey{Market: k.Market, Code: k.Code}
	}
	return s.store.ArrangeWatch(ctx, groups, order)
}

// entries returns the listing. The first caller waits for the download; later
// an old listing is served while a new one is fetched behind it.
func (s *Securities) entries(ctx context.Context) ([]entry, error) {
	if s.dir == nil {
		return nil, ErrUnavailable
	}
	s.mu.Lock()
	listed, due := s.listed, !s.now().Before(s.next)
	s.mu.Unlock()
	if listed != nil && !due {
		return listed, nil
	}
	shared := context.WithoutCancel(ctx)
	done := s.download.DoChan("", func() (any, error) { return s.fetch(shared) })
	if listed != nil {
		return listed, nil
	}
	select {
	case <-ctx.Done():
		return nil, ctx.Err()
	case r := <-done:
		if r.Err != nil {
			return nil, r.Err
		}
		return r.Val.([]entry), nil
	}
}

func (s *Securities) fetch(ctx context.Context) ([]entry, error) {
	ctx, cancel := context.WithTimeout(ctx, directoryTimeout)
	defer cancel()
	all, err := s.dir.Securities(ctx)
	s.mu.Lock()
	defer s.mu.Unlock()
	if err != nil {
		if s.listed != nil {
			s.next = s.now().Add(directoryRetry)
			slog.WarnContext(ctx, "keeping the old securities listing", "err", err)
		}
		return nil, err
	}
	listed := make([]entry, len(all))
	for i, sec := range all {
		sec.Code = classify.KeyOf(sec.Market, sec.Code).Code
		listed[i] = entry{Security: sec, name: fold(sec.Name)}
	}
	s.listed, s.next = listed, s.now().Add(directoryAge)
	return listed, nil
}

// listedName is the security's name when the listing is already here; it never
// waits for the download.
func (s *Securities) listedName(k classify.Key) string {
	s.mu.Lock()
	defer s.mu.Unlock()
	i := slices.IndexFunc(s.listed, func(e entry) bool { return e.Market == k.Market && e.Code == k.Code })
	if i < 0 {
		return ""
	}
	return s.listed[i].Name
}
