package app

import (
	"context"
	"errors"
	"fmt"
	"log/slog"
	"net/url"
	"regexp"
	"slices"
	"strings"
	"sync"
	"time"
	"unicode"

	"github.com/google/uuid"

	"github.com/1ncarnati0n/PBai_backEnd/internal/domain"
)

const (
	researchEvery   = 7 * 24 * time.Hour
	researchRetry   = 6 * time.Hour
	researchOverlap = 30 * 24 * time.Hour // an index can list a paper weeks late
	researchFirst   = 180 * 24 * time.Hour
	maxReading      = 30 // papers for one search
	maxListed       = 100
	minQuote        = 20 // letters; a shorter one could be in any paper
)

var ErrPapers = errors.New("논문 목록을 읽지 못했습니다. 잠시 뒤 다시 시도하세요")

// PaperIndex knows what has been published.
type PaperIndex interface {
	// Recent may return papers along with an error, when one of several indexes failed.
	Recent(ctx context.Context, since time.Time) ([]domain.Paper, error)
	// Find gives domain.ErrNotFound only when the index says there is no such source.
	Find(ctx context.Context, id string) (domain.Paper, error)
}

type ResearchStore interface {
	AddPaper(ctx context.Context, p domain.StoredPaper) (bool, error)
	Papers(ctx context.Context) ([]domain.StoredPaper, error)
	AddPaperNote(ctx context.Context, n domain.PaperNote) error
	PaperNotes(ctx context.Context) ([]domain.PaperNote, error) // oldest first
	AddPaperFetch(ctx context.Context, f domain.PaperFetch) error
	PaperFetches(ctx context.Context, limit int) ([]domain.PaperFetch, error) // latest first
	AddResearchRun(ctx context.Context, r domain.ResearchRun, found []domain.Candidate) error
	ResearchRuns(ctx context.Context) ([]domain.ResearchRun, error)
	Candidates(ctx context.Context) ([]domain.Candidate, error) // latest first
	Strategies(ctx context.Context) ([]domain.Strategy, error)
}

type ResearchView struct {
	Papers     []SourceView    `json:"papers" doc:"Unread first, then the latest; at most 100"`
	Total      int             `json:"total"`
	Unread     int             `json:"unread" doc:"With something to read, and not read by the agent yet"`
	Reading    int             `json:"reading" doc:"How many the next search reads"`
	LookedAt   *time.Time      `json:"lookedAt" nullable:"true" doc:"Last look for new papers"`
	Notice     string          `json:"notice" doc:"What went wrong in it; empty otherwise"`
	Candidates []CandidateView `json:"candidates" doc:"Latest first, screened-out ones too"`
	LastNone   string          `json:"lastNone" doc:"Why the latest search proposed nothing, in the agent's words; empty when it did"`
}

type SourceView struct {
	domain.StoredPaper
	Note string `json:"note" doc:"The user's; may be empty"`
	Read bool   `json:"read" doc:"The agent has read it since the note was written"`
}

type CandidateView struct {
	ID    string    `json:"id"`
	RunID string    `json:"runId" doc:"Of the agent, to see what was sent"`
	At    time.Time `json:"at"`
	domain.CandidateBody
	TriedBefore  bool   `json:"triedBefore" doc:"The same rules have been backtested"`
	PreprintOnly bool   `json:"preprintOnly" doc:"No cited source has been reviewed"`
	StrategyID   string `json:"strategyId" doc:"The strategy registered from it; empty for none"`
}

// Draft is a candidate as the agent wrote it, before any check.
type Draft struct {
	Name, Hypothesis, Against string
	Weights                   []domain.BacktestWeight
	Rebalance                 string
	TrendMonths               int
	Citations                 []DraftCitation
}

type DraftCitation struct{ ID, Title, Quote string }

// Research gathers papers and keeps the candidates drawn from them. It can
// neither register a strategy nor run a backtest: only the user's own request does.
type Research struct {
	store     ResearchStore
	index     PaperIndex
	backtests *Backtests
	log       *slog.Logger
	now       func() time.Time
	mu        sync.Mutex // one look at a time
}

func NewResearch(s ResearchStore, x PaperIndex, b *Backtests, log *slog.Logger) *Research {
	return &Research{store: s, index: x, backtests: b, log: log, now: time.Now}
}

func (s *Research) id() string { return uuid.Must(uuid.NewV7()).String() }

func (s *Research) Get(ctx context.Context) (ResearchView, error) {
	v := ResearchView{Papers: []SourceView{}, Candidates: []CandidateView{}}
	papers, err := s.papers(ctx)
	if err != nil {
		return v, err
	}
	v.Total = len(papers)
	for _, p := range papers {
		if !p.Read && readable(p) {
			v.Unread++
		}
	}
	v.Reading = min(v.Unread, maxReading)
	v.Papers = papers[:min(len(papers), maxListed)]
	fetches, err := s.store.PaperFetches(ctx, 1)
	if err != nil {
		return v, err
	}
	if len(fetches) > 0 {
		v.LookedAt, v.Notice = &fetches[0].At, fetches[0].Error
	}
	runs, err := s.store.ResearchRuns(ctx)
	if err != nil {
		return v, err
	}
	if len(runs) > 0 {
		v.LastNone = runs[0].None
	}
	found, err := s.store.Candidates(ctx)
	if err != nil {
		return v, err
	}
	registered, err := s.store.Strategies(ctx)
	if err != nil {
		return v, err
	}
	for _, c := range found {
		x := CandidateView{ID: c.ID, RunID: c.RunID, At: c.At, CandidateBody: c.Body, PreprintOnly: true}
		for _, y := range c.Body.Citations {
			x.PreprintOnly = x.PreprintOnly && y.Kind == "preprint"
		}
		for _, r := range registered {
			if r.Card.CandidateID == c.ID {
				x.StrategyID = r.ID
			}
		}
		if len(c.Body.Problems) == 0 {
			if x.TriedBefore, _, err = s.backtests.tried(ctx, c.Body.Spec); err != nil {
				return v, err
			}
		}
		v.Candidates = append(v.Candidates, x)
	}
	return v, nil
}

func readable(p SourceView) bool { return !p.Retracted && (p.Abstract != "" || p.Note != "") }

// papers has the unread first; the user's own before the rest, then by date.
func (s *Research) papers(ctx context.Context) ([]SourceView, error) {
	all, err := s.store.Papers(ctx)
	if err != nil {
		return nil, err
	}
	notes, err := s.store.PaperNotes(ctx)
	if err != nil {
		return nil, err
	}
	runs, err := s.store.ResearchRuns(ctx)
	if err != nil {
		return nil, err
	}
	noted, read := map[string]domain.PaperNote{}, map[string]time.Time{}
	for _, n := range notes {
		noted[n.PaperID] = n
	}
	for _, r := range slices.Backward(runs) {
		for _, id := range r.Read {
			read[id] = r.At
		}
	}
	out := make([]SourceView, len(all))
	for i, p := range all {
		at, seen := read[p.ID]
		out[i] = SourceView{StoredPaper: p, Note: noted[p.ID].Text, Read: seen && !noted[p.ID].At.After(at)}
	}
	first := func(b bool) int {
		if b {
			return 0
		}
		return 1
	}
	slices.SortStableFunc(out, func(a, b SourceView) int {
		if d := first(!a.Read) - first(!b.Read); d != 0 {
			return d
		}
		if d := first(a.ByUser) - first(b.ByUser); d != 0 {
			return d
		}
		return strings.Compare(b.Published, a.Published)
	})
	return out, nil
}

// Reading is what the next search reads.
func (s *Research) Reading(ctx context.Context) ([]SourceView, error) {
	all, err := s.papers(ctx)
	if err != nil {
		return nil, err
	}
	all = slices.DeleteFunc(all, func(p SourceView) bool { return p.Read || !readable(p) })
	return all[:min(len(all), maxReading)], nil
}

// Rules are the ones already tried or written down, as one line each.
func (s *Research) Rules(ctx context.Context) ([]string, error) {
	tests, err := s.backtests.List(ctx)
	if err != nil {
		return nil, err
	}
	kept, err := s.store.Strategies(ctx)
	if err != nil {
		return nil, err
	}
	var out []string
	add := func(b domain.BacktestSpec) {
		if line := DescribeRules(b); !slices.Contains(out, line) {
			out = append(out, line)
		}
	}
	for _, k := range kept {
		add(k.Card.Spec)
	}
	for _, t := range tests.Items {
		add(t.Spec)
	}
	return out[:min(len(out), 40)], nil
}

// DescribeRules says what a spec does with money, without its costs and taxes.
func DescribeRules(b domain.BacktestSpec) string {
	var parts []string
	for _, w := range b.Weights {
		parts = append(parts, fmt.Sprintf("%s %s%%", w.Asset, w.Pct))
	}
	return fmt.Sprintf("%s; rebalance %s; trendMonths %d", strings.Join(parts, " + "), b.Rebalance, b.TrendMonths)
}

// Refresh looks for new papers now.
func (s *Research) Refresh(ctx context.Context) (ResearchView, error) {
	if err := s.look(ctx); err != nil {
		return ResearchView{}, err
	}
	return s.Get(ctx)
}

// Advance looks once a week, and sooner after a failure. It never calls the agent.
func (s *Research) Advance(ctx context.Context) error {
	last, err := s.store.PaperFetches(ctx, 1)
	if err != nil {
		return err
	}
	if len(last) > 0 {
		wait := researchEvery
		if last[0].Error != "" {
			wait = researchRetry
		}
		if s.now().Sub(last[0].At) < wait {
			return nil
		}
	}
	return s.look(ctx)
}

func (s *Research) look(ctx context.Context) error {
	s.mu.Lock()
	defer s.mu.Unlock()
	fetches, err := s.store.PaperFetches(ctx, 1000)
	if err != nil {
		return err
	}
	now := s.now().UTC()
	since := now.Add(-researchFirst)
	for _, f := range fetches {
		if f.Error == "" {
			since = f.At.Add(-researchOverlap)
			break
		}
	}
	found, failed := s.index.Recent(ctx, since)
	if ctx.Err() != nil {
		return ctx.Err()
	}
	f := domain.PaperFetch{ID: s.id(), At: now}
	for _, p := range found {
		added, err := s.store.AddPaper(ctx, domain.StoredPaper{Paper: p, AddedAt: now})
		if err != nil {
			return err
		}
		if added {
			f.Added++
		}
	}
	if failed != nil {
		s.log.Warn("could not read every index of papers", "err", failed)
		f.Error = "일부 목록을 읽지 못했습니다. 몇 시간 뒤 다시 시도합니다"
	}
	if err := s.store.AddPaperFetch(ctx, f); err != nil {
		return err
	}
	if failed != nil && len(found) == 0 {
		return ErrPapers
	}
	return nil
}

var (
	doiRE   = regexp.MustCompile(`(?i)10\.\d{4,9}/[^\s"<>]+`)
	arxivRE = regexp.MustCompile(`(?i)(?:arxiv[:./]|arxiv\.org/(?:abs|pdf)/|^)(\d{4}\.\d{4,5})(?:v\d+)?(?:\.pdf)?$`)
	isbnRE  = regexp.MustCompile(`^(?i:isbn[:\s]*)?([\d\- ]{9,17}[\dXx])$`)
)

// paperID reads a DOI, an arXiv number or an ISBN, bare or in a link. Empty when it is none.
func paperID(s string) string {
	s = strings.TrimSpace(s)
	if u, err := url.PathUnescape(s); err == nil {
		s = u
	}
	if m := doiRE.FindString(s); m != "" {
		m = strings.ToLower(strings.TrimRight(m, ".,;)"))
		if id, ok := strings.CutPrefix(m, "10.48550/arxiv."); ok { // the same preprint under its DOI
			return "arxiv:" + regexp.MustCompile(`v\d+$`).ReplaceAllString(id, "")
		}
		return "doi:" + m
	}
	if m := arxivRE.FindStringSubmatch(s); m != nil {
		return "arxiv:" + m[1]
	}
	if m := isbnRE.FindStringSubmatch(s); m != nil {
		if n := isbn13(strings.NewReplacer("-", "", " ", "").Replace(m[1])); n != "" {
			return "isbn:" + n
		}
	}
	return ""
}

// isbn13 checks the last digit and writes the old short form as the long one.
func isbn13(s string) string {
	last := func(first string) byte {
		sum := 0
		for i, c := range first {
			sum += int(c-'0') * (1 + 2*(i%2))
		}
		return byte('0' + (10-sum%10)%10)
	}
	switch len(s) {
	case 13:
		if strings.ContainsAny(s, "Xx") || last(s[:12]) != s[12] {
			return ""
		}
		return s
	case 10:
		sum := 0
		for i, c := range strings.ToUpper(s) {
			d := int(c - '0')
			if c == 'X' {
				if i != 9 {
					return ""
				}
				d = 10
			}
			sum += d * (10 - i)
		}
		if sum%11 != 0 {
			return ""
		}
		return "978" + s[:9] + string(last("978"+s[:9]))
	}
	return ""
}

// Add puts a source of the user's on the list, with what they noted from it.
func (s *Research) Add(ctx context.Context, ref, note string) (ResearchView, error) {
	id := paperID(ref)
	if id == "" {
		return ResearchView{}, fmt.Errorf("%w: DOI, arXiv 번호, ISBN 가운데 하나를 적으세요", ErrInvalid)
	}
	all, err := s.store.Papers(ctx)
	if err != nil {
		return ResearchView{}, err
	}
	if !slices.ContainsFunc(all, func(p domain.StoredPaper) bool { return p.ID == id }) {
		p, err := s.index.Find(ctx, id)
		switch {
		case errors.Is(err, domain.ErrNotFound):
			return ResearchView{}, fmt.Errorf("%w: 그런 자료를 찾지 못했습니다. 번호를 확인하세요", ErrInvalid)
		case err != nil:
			s.log.Warn("could not look up a source", "err", err)
			return ResearchView{}, ErrPapers
		case p.Retracted:
			return ResearchView{}, fmt.Errorf("%w: 철회된 논문입니다: %s", ErrInvalid, p.Title)
		}
		if _, err := s.store.AddPaper(ctx, domain.StoredPaper{Paper: p, AddedAt: s.now().UTC(), ByUser: true}); err != nil {
			return ResearchView{}, err
		}
	}
	if note = strings.TrimSpace(note); note != "" {
		if err := s.store.AddPaperNote(ctx, domain.PaperNote{ID: s.id(), PaperID: id, At: s.now().UTC(), Text: note}); err != nil {
			return ResearchView{}, err
		}
	}
	return s.Get(ctx)
}

// Check turns drafts into candidates and lists what is wrong with each. The
// sources are looked up here and now; nothing the agent says of them is believed.
func (s *Research) Check(ctx context.Context, drafts []Draft) ([]domain.CandidateBody, error) {
	data, err := s.backtests.Data(ctx)
	if err != nil {
		return nil, err
	}
	papers, err := s.papers(ctx)
	if err != nil {
		return nil, err
	}
	kept, err := s.store.Strategies(ctx)
	if err != nil {
		return nil, err
	}
	var out []domain.CandidateBody
	for _, d := range drafts {
		c := domain.CandidateBody{Name: cut(d.Name, 60), Hypothesis: cut(d.Hypothesis, 1000), Against: cut(d.Against, 1000), Spec: data.Defaults, Citations: []domain.Citation{}, Problems: []string{}}
		problem := func(format string, a ...any) { c.Problems = append(c.Problems, fmt.Sprintf(format, a...)) }
		if c.Name == "" || c.Hypothesis == "" || c.Against == "" {
			problem("이름, 통할 까닭, 통하지 않을 까닭 가운데 빠진 것이 있습니다")
		}
		c.Spec.Weights, c.Spec.Rebalance, c.Spec.TrendMonths = d.Weights, d.Rebalance, d.TrendMonths
		if c.Spec.Weights == nil {
			c.Spec.Weights = []domain.BacktestWeight{}
		}
		if spec, err := normalise(c.Spec); err != nil {
			problem("규칙: %s", strings.TrimPrefix(err.Error(), ErrInvalid.Error()+": "))
		} else {
			c.Spec = spec
			if slices.ContainsFunc(kept, func(x domain.Strategy) bool { return sameRules(x.Card.Spec, spec) }) {
				problem("이미 적어 둔 전략과 규칙이 같습니다")
			}
			if slices.ContainsFunc(out, func(x domain.CandidateBody) bool { return sameRules(x.Spec, spec) }) {
				problem("앞의 후보와 규칙이 같습니다")
			}
		}
		if len(d.Citations) == 0 {
			problem("인용한 자료가 없습니다")
		}
		for _, x := range d.Citations[:min(len(d.Citations), 5)] {
			y, wrong, err := s.cite(ctx, x, papers)
			if err != nil {
				return nil, err
			}
			c.Citations = append(c.Citations, y)
			if wrong != "" {
				problem("인용 '%s': %s", y.Title, wrong)
			}
		}
		out = append(out, c)
	}
	return out, nil
}

func (s *Research) cite(ctx context.Context, x DraftCitation, papers []SourceView) (domain.Citation, string, error) {
	y := domain.Citation{ID: paperID(x.ID), Title: cut(x.Title, 300), Quote: cut(x.Quote, 1000)}
	if y.ID == "" {
		y.ID = cut(x.ID, 100)
		return y, "DOI나 arXiv 번호가 아닙니다", nil
	}
	var known SourceView
	if i := slices.IndexFunc(papers, func(p SourceView) bool { return p.ID == y.ID }); i >= 0 {
		known = papers[i]
	}
	// Looked up again even when known: it may have been withdrawn since.
	p, err := s.index.Find(ctx, y.ID)
	switch {
	case ctx.Err() != nil:
		return y, "", ctx.Err()
	case errors.Is(err, domain.ErrNotFound) && known.ID == "":
		return y, "그런 자료가 없습니다", nil
	case err != nil && known.ID == "":
		s.log.Warn("could not look up a citation", "err", err)
		return y, "있는 자료인지 지금 확인하지 못했습니다", nil
	case err != nil:
		p = known.Paper
	}
	if !sameTitle(p.Title, x.Title) {
		return y, "그 번호의 자료는 제목이 다릅니다: " + p.Title, nil
	}
	y.Found, y.Title, y.Venue, y.Date, y.Kind, y.URL = true, p.Title, p.Venue, p.Published, p.Kind, p.URL
	if p.Retracted {
		return y, "철회된 논문입니다", nil
	}
	quote := loose(x.Quote)
	switch {
	case len([]rune(quote)) < minQuote:
		return y, "옮긴 문장이 없거나 너무 짧습니다", nil
	case strings.Contains(loose(p.Abstract), quote) || strings.Contains(loose(known.Abstract), quote):
	case strings.Contains(loose(known.Note), quote):
		y.FromNote = true
	default:
		return y, "옮긴 문장이 초록에 없습니다", nil
	}
	return y, "", nil
}

// Keep stores what came of a search: the papers read, and every candidate.
func (s *Research) Keep(ctx context.Context, runID string, read []string, none string, found []domain.CandidateBody) error {
	now := s.now().UTC()
	list := make([]domain.Candidate, len(found))
	for i, c := range found {
		list[i] = domain.Candidate{ID: s.id(), RunID: runID, At: now, Body: c}
	}
	return s.store.AddResearchRun(ctx, domain.ResearchRun{RunID: runID, At: now, Read: read, None: cut(none, 1000)}, list)
}

func cut(s string, n int) string {
	r := []rune(strings.TrimSpace(s))
	return string(r[:min(len(r), n)])
}

// loose keeps letters, digits and what changes a figure, so that hyphens, quote marks and spacing do not matter.
func loose(s string) string {
	return strings.Map(func(r rune) rune {
		if unicode.IsLetter(r) || unicode.IsDigit(r) || strings.ContainsRune("%.", r) {
			return unicode.ToLower(r)
		}
		return -1
	}, s)
}

// sameTitle lets a subtitle be left out.
func sameTitle(a, b string) bool {
	a, b = strings.ReplaceAll(loose(a), ".", ""), strings.ReplaceAll(loose(b), ".", "")
	if len(a) > len(b) {
		a, b = b, a
	}
	return a != "" && (a == b || len([]rune(a)) >= 20 && strings.HasPrefix(b, a))
}
