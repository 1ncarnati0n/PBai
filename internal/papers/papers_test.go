package papers

import (
	"errors"
	"io"
	"net/http"
	"net/http/httptest"
	"strings"
	"testing"
	"time"

	"github.com/1ncarnati0n/PBai_backEnd/internal/domain"
)

const (
	oneWork = `{"doi":"https://doi.org/10.1111/JOFI.1","title":"Trend <i>Following</i> &amp; Bonds","publication_date":"2026-11-02","type":"article","is_retracted":false,
		"abstract_inverted_index":{"works":[2],"Trend":[0],"following":[1],"sometimes.":[3]},
		"primary_location":{"source":{"display_name":"The Journal of Finance","type":"journal"}},"authorships":[{"author":{"display_name":"A. Writer"}}]}`
	otherWork = `{"doi":"https://doi.org/10.1111/x","title":"Board Gender and Firm Value","publication_date":"2026-11-01","type":"article","abstract_inverted_index":{"Boards.":[0]},"primary_location":{"source":null},"authorships":[]}`
	feed      = `<?xml version="1.0"?><feed xmlns="http://www.w3.org/2005/Atom">
		<entry><id>http://arxiv.org/abs/2611.41189v2</id><title>Regimes for
 Asset Allocation</title><summary>About asset allocation.</summary><published>2026-11-30T13:42:57Z</published><author><name>B. Writer</name></author></entry>
		<entry><id>http://arxiv.org/abs/2501.00001v1</id><title>Old Asset Allocation</title><summary>Old.</summary><published>2025-01-01T00:00:00Z</published></entry></feed>`
)

func serve(t *testing.T, arxivDown bool) *Index {
	t.Helper()
	srv := httptest.NewServer(http.HandlerFunc(func(w http.ResponseWriter, r *http.Request) {
		if a := r.Header.Get("User-Agent"); a != agentName {
			t.Errorf("agent %q", a)
		}
		switch {
		case r.URL.Path == "/works":
			io.WriteString(w, `{"results":[`+oneWork+`,`+otherWork+`]}`)
		case r.URL.Path == "/works/doi:10.1111/jofi.1":
			io.WriteString(w, oneWork)
		case strings.HasPrefix(r.URL.Path, "/works/"):
			w.WriteHeader(http.StatusNotFound)
		case r.URL.Path == "/arxiv" && arxivDown:
			w.WriteHeader(http.StatusServiceUnavailable)
		case r.URL.Path == "/arxiv":
			io.WriteString(w, feed)
		case r.URL.Path == "/books" && strings.Contains(r.URL.RawQuery, "9780306406157"):
			io.WriteString(w, `{"ISBN:9780306406157":{"title":"A Book","subtitle":"On Saving","publish_date":"2020","publishers":[{"name":"P"}],"authors":[{"name":"C"}],"url":"https://openlibrary.org/x"}}`)
		default:
			io.WriteString(w, `{}`)
		}
	}))
	t.Cleanup(srv.Close)
	return &Index{openAlex: srv.URL + "/", arxiv: srv.URL + "/arxiv", library: srv.URL + "/books", http: srv.Client()}
}

func TestRecentKeepsWhatIsOnTopic(t *testing.T) {
	since := time.Date(2026, 10, 1, 0, 0, 0, 0, time.UTC)
	got, err := serve(t, false).Recent(t.Context(), since)
	if err != nil || len(got) != 2 {
		t.Fatalf("%v %+v", err, got)
	}
	a, b := got[0], got[1]
	if a.ID != "doi:10.1111/jofi.1" || a.Title != "Trend Following & Bonds" || a.Abstract != "Trend following works sometimes." || a.Kind != "journal" || a.Authors[0] != "A. Writer" {
		t.Errorf("%+v", a)
	}
	if b.ID != "arxiv:2611.41189" || b.Title != "Regimes for Asset Allocation" || b.Kind != "preprint" || b.Published != "2026-11-30" {
		t.Errorf("%+v", b)
	}
	if got, err = serve(t, true).Recent(t.Context(), since); err == nil || len(got) != 1 {
		t.Errorf("one index down: %v %+v", err, got)
	}
}

func TestFind(t *testing.T) {
	x := serve(t, false)
	for id, title := range map[string]string{"doi:10.1111/jofi.1": "Trend Following & Bonds", "arxiv:2611.41189": "Regimes for Asset Allocation", "isbn:9780306406157": "A Book: On Saving"} {
		if p, err := x.Find(t.Context(), id); err != nil || p.ID != id || p.Title != title {
			t.Errorf("%s: %v %+v", id, err, p)
		}
	}
	for _, id := range []string{"doi:10.1111/none", "arxiv:2699.99999", "isbn:9780000000002", "x"} {
		if _, err := x.Find(t.Context(), id); !errors.Is(err, domain.ErrNotFound) {
			t.Errorf("%s: %v", id, err)
		}
	}
	if _, err := serve(t, true).Find(t.Context(), "arxiv:2611.41189"); err == nil || errors.Is(err, domain.ErrNotFound) {
		t.Errorf("an index that is down said there is no such paper: %v", err)
	}
}
