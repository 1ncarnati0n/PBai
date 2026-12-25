// Package papers finds research in open indexes: OpenAlex for reviewed
// journals and DOIs, arXiv for preprints, Open Library for books. All three
// are free, need no key and let descriptive data be stored (OpenAlex and arXiv
// under CC0; checked 2026-12-25). Only titles, abstracts and the like are
// read, never a full text.
package papers

import (
	"context"
	"encoding/json"
	"encoding/xml"
	"errors"
	"fmt"
	"html"
	"io"
	"net/http"
	"net/url"
	"regexp"
	"slices"
	"strings"
	"sync"
	"time"

	"github.com/1ncarnati0n/PBai_backEnd/internal/domain"
)

const (
	openAlexURL = "https://api.openalex.org/"
	arxivURL    = "https://export.arxiv.org/api/query"
	libraryURL  = "https://openlibrary.org/api/books"
	maxBody     = 16 << 20
	arxivPause  = 3 * time.Second // its terms: one request every three seconds
	agentName   = "portfolio-research-reader/1.0"

	// Journal of Finance, Financial Analysts Journal, Journal of Financial Economics,
	// JFQA, Journal of Portfolio Management, Review of Financial Studies.
	journals = "S5353659|S162525099|S149240962|S193228710|S143806524|S170137484"
	fields   = "id,doi,title,publication_date,type,is_retracted,abstract_inverted_index,primary_location,authorships"
	// What the backtests here can express: how much in stocks, bonds and bills, when to restore it, and trend.
	arxivTopics = `(cat:q-fin.PM OR cat:q-fin.ST OR cat:q-fin.GN) AND (abs:"asset allocation" OR abs:rebalancing OR abs:"trend following" OR abs:"time series momentum" OR abs:"market timing" OR abs:"stock-bond")`
)

var (
	about = regexp.MustCompile(`(?i)asset allocation|rebalanc|trend[- ]following|time[- ]series momentum|market timing|moving average|equity premium|stock[-– ]+(?:and )?bond|buy[- ]and[- ]hold|drawdown|international diversification|volatility[- ]managed|currency hedg|portfolio choice`)
	tags  = regexp.MustCompile(`<[^>]*>`)
	space = regexp.MustCompile(`\s+`)
	ver   = regexp.MustCompile(`v\d+$`)
)

type Index struct {
	openAlex, arxiv, library string
	http                     *http.Client
	pause                    time.Duration
	mu                       sync.Mutex // one arXiv request at a time
	last                     time.Time
}

func New() *Index {
	return &Index{openAlex: openAlexURL, arxiv: arxivURL, library: libraryURL, pause: arxivPause, http: &http.Client{Timeout: 30 * time.Second}}
}

// Recent gives papers published since then on what the backtests can express.
// When one index fails, what the other gave comes with the error.
func (x *Index) Recent(ctx context.Context, since time.Time) ([]domain.Paper, error) {
	reviewed, err := x.journals(ctx, since)
	preprints, err2 := x.preprints(ctx, since)
	return slices.DeleteFunc(slices.Concat(reviewed, preprints), func(p domain.Paper) bool {
		return p.Abstract == "" || p.Retracted || !about.MatchString(p.Title+" "+p.Abstract)
	}), errors.Join(err, err2)
}

// Find looks one up by its ID. domain.ErrNotFound means the index says there is none.
func (x *Index) Find(ctx context.Context, id string) (domain.Paper, error) {
	kind, rest, _ := strings.Cut(id, ":")
	switch kind {
	case "doi":
		var w work
		if err := x.json(ctx, x.openAlex+"works/doi:"+(&url.URL{Path: rest}).EscapedPath()+"?select="+fields, &w); err != nil {
			return domain.Paper{}, err
		}
		p := w.paper()
		p.ID = id
		return p, nil
	case "arxiv":
		out, err := x.query(ctx, url.Values{"id_list": {rest}})
		if err != nil {
			return domain.Paper{}, err
		}
		for _, p := range out {
			if p.ID == id {
				return p, nil
			}
		}
		return domain.Paper{}, domain.ErrNotFound
	case "isbn":
		return x.book(ctx, id, rest)
	}
	return domain.Paper{}, domain.ErrNotFound
}

type work struct {
	DOI       string           `json:"doi"`
	Title     string           `json:"title"`
	Published string           `json:"publication_date"`
	Type      string           `json:"type"`
	Retracted bool             `json:"is_retracted"`
	Words     map[string][]int `json:"abstract_inverted_index"`
	Location  struct {
		Source struct {
			Name string `json:"display_name"`
			Type string `json:"type"`
		} `json:"source"`
	} `json:"primary_location"`
	Authors []struct {
		Author struct {
			Name string `json:"display_name"`
		} `json:"author"`
	} `json:"authorships"`
}

func (w work) paper() domain.Paper {
	doi := strings.ToLower(strings.TrimPrefix(w.DOI, "https://doi.org/"))
	p := domain.Paper{ID: "doi:" + doi, Title: plain(w.Title), Authors: []string{}, Venue: w.Location.Source.Name, Published: w.Published,
		Kind: "other", Abstract: plain(abstract(w.Words)), Retracted: w.Retracted, URL: "https://doi.org/" + doi}
	switch {
	case w.Type == "preprint" || w.Location.Source.Type == "repository":
		p.Kind = "preprint"
	case w.Type == "book":
		p.Kind = "book"
	case w.Location.Source.Type == "journal":
		p.Kind = "journal"
	}
	for i, a := range w.Authors {
		if i == 10 {
			break
		}
		p.Authors = append(p.Authors, a.Author.Name)
	}
	return p
}

// abstract puts the words back at their places.
func abstract(words map[string][]int) string {
	n := 0
	for _, at := range words {
		n += len(at)
	}
	out := make([]string, n)
	for w, at := range words {
		for _, i := range at {
			if i >= 0 && i < n {
				out[i] = w
			}
		}
	}
	return strings.Join(out, " ")
}

func (x *Index) journals(ctx context.Context, since time.Time) ([]domain.Paper, error) {
	q := url.Values{"filter": {"primary_location.source.id:" + journals + ",from_publication_date:" + since.Format(time.DateOnly)},
		"sort": {"publication_date:desc"}, "per-page": {"100"}, "select": {fields}}
	var out []domain.Paper
	for page := 1; page <= 3; page++ {
		q.Set("page", fmt.Sprint(page))
		var v struct {
			Results []work `json:"results"`
		}
		if err := x.json(ctx, x.openAlex+"works?"+q.Encode(), &v); err != nil {
			return out, err
		}
		for _, w := range v.Results {
			if w.DOI != "" && w.Title != "" {
				out = append(out, w.paper())
			}
		}
		if len(v.Results) < 100 {
			break
		}
	}
	return out, nil
}

func (x *Index) preprints(ctx context.Context, since time.Time) ([]domain.Paper, error) {
	out, err := x.query(ctx, url.Values{"search_query": {arxivTopics}, "sortBy": {"submittedDate"}, "sortOrder": {"descending"}, "max_results": {"50"}})
	day := since.Format(time.DateOnly)
	return slices.DeleteFunc(out, func(p domain.Paper) bool { return p.Published < day }), err
}

func (x *Index) query(ctx context.Context, q url.Values) ([]domain.Paper, error) {
	x.mu.Lock()
	defer x.mu.Unlock()
	select {
	case <-ctx.Done():
		return nil, ctx.Err()
	case <-time.After(time.Until(x.last.Add(x.pause))):
	}
	body, err := x.get(ctx, x.arxiv+"?"+q.Encode())
	x.last = time.Now()
	if err != nil {
		return nil, err
	}
	var feed struct {
		Entries []struct {
			ID        string `xml:"id"`
			Title     string `xml:"title"`
			Summary   string `xml:"summary"`
			Published string `xml:"published"`
			Authors   []struct {
				Name string `xml:"name"`
			} `xml:"author"`
		} `xml:"entry"`
	}
	if err := xml.Unmarshal(body, &feed); err != nil {
		return nil, fmt.Errorf("arxiv: %w", err)
	}
	var out []domain.Paper
	for _, e := range feed.Entries {
		_, id, ok := strings.Cut(e.ID, "/abs/")
		if !ok || len(e.Published) < 10 {
			continue // an error comes as an entry too
		}
		id = ver.ReplaceAllString(id, "")
		p := domain.Paper{ID: "arxiv:" + id, Title: plain(e.Title), Authors: []string{}, Venue: "arXiv", Published: e.Published[:10], Kind: "preprint",
			Abstract: plain(e.Summary), URL: "https://arxiv.org/abs/" + id}
		for i, a := range e.Authors {
			if i == 10 {
				break
			}
			p.Authors = append(p.Authors, a.Name)
		}
		out = append(out, p)
	}
	return out, nil
}

func (x *Index) book(ctx context.Context, id, isbn string) (domain.Paper, error) {
	type name struct {
		Name string `json:"name"`
	}
	var v map[string]struct {
		Title      string `json:"title"`
		Subtitle   string `json:"subtitle"`
		Date       string `json:"publish_date"`
		URL        string `json:"url"`
		Authors    []name `json:"authors"`
		Publishers []name `json:"publishers"`
	}
	if err := x.json(ctx, x.library+"?"+url.Values{"bibkeys": {"ISBN:" + isbn}, "format": {"json"}, "jscmd": {"data"}}.Encode(), &v); err != nil {
		return domain.Paper{}, err
	}
	b, ok := v["ISBN:"+isbn]
	if !ok || b.Title == "" {
		return domain.Paper{}, domain.ErrNotFound
	}
	p := domain.Paper{ID: id, Title: plain(b.Title), Authors: []string{}, Published: b.Date, Kind: "book", URL: b.URL}
	if b.Subtitle != "" {
		p.Title += ": " + plain(b.Subtitle)
	}
	for _, a := range b.Authors {
		p.Authors = append(p.Authors, a.Name)
	}
	if len(b.Publishers) > 0 {
		p.Venue = b.Publishers[0].Name
	}
	return p, nil
}

func plain(s string) string {
	return strings.TrimSpace(space.ReplaceAllString(html.UnescapeString(tags.ReplaceAllString(s, "")), " "))
}

func (x *Index) json(ctx context.Context, url string, v any) error {
	body, err := x.get(ctx, url)
	if err != nil {
		return err
	}
	if err := json.Unmarshal(body, v); err != nil {
		return fmt.Errorf("%s: %w", url, err)
	}
	return nil
}

func (x *Index) get(ctx context.Context, url string) ([]byte, error) {
	req, err := http.NewRequestWithContext(ctx, http.MethodGet, url, nil)
	if err != nil {
		return nil, err
	}
	req.Header.Set("User-Agent", agentName)
	res, err := x.http.Do(req)
	if err != nil {
		return nil, err
	}
	defer res.Body.Close()
	switch res.StatusCode {
	case http.StatusOK:
		return io.ReadAll(io.LimitReader(res.Body, maxBody))
	case http.StatusNotFound:
		return nil, domain.ErrNotFound
	}
	return nil, fmt.Errorf("%s answered %d", req.URL.Host, res.StatusCode)
}
