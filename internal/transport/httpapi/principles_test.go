package httpapi

import (
	"encoding/json"
	"strings"
	"testing"

	"github.com/1ncarnati0n/PBai_backEnd/internal/app"
)

func TestPrinciplesOverHTTP(t *testing.T) {
	srv := newServer(t)
	auth, url := "Bearer "+token, srv.URL+"/api/v1/principles"
	do(t, "GET", srv.URL+"/api/v1/portfolio", auth, "") // stores the first snapshot
	var v app.PrinciplesView
	if err := json.NewDecoder(do(t, "GET", url, auth, "").Body).Decode(&v); err != nil {
		t.Fatal(err)
	}
	b, _ := json.Marshal(v.Principles)
	// The suggested values go back in as they came out.
	p := strings.NewReplacer(`"held":"unknown"`, `"held":"none"`, `"monthlyEssentialKrw":null`, `"monthlyEssentialKrw":"1000000"`,
		`"nearTermGoalsKrw":null`, `"nearTermGoalsKrw":"0"`, `"maxLossKrw":null`, `"maxLossKrw":"5000000"`).Replace(string(b))
	put := func(base, confirmed, p string) int {
		t.Helper()
		return do(t, "PUT", url, auth, `{"baseVersion":`+base+`,"confirmed":`+confirmed+`,"principles":`+p+`}`).StatusCode
	}
	if res := do(t, "POST", url+"/preview", auth, p); res.StatusCode != 200 {
		t.Fatalf("preview = %d", res.StatusCode)
	} else {
		var a app.Assessment
		if err := json.NewDecoder(res.Body).Decode(&a); err != nil || a.Decision.State != app.Allowed || a.RiskCap == nil {
			t.Errorf("preview: %+v, %v", a, err)
		}
	}
	raised := strings.Replace(p, `"5000000"`, `"6000000"`, 1)
	for _, c := range []struct {
		name, base, confirmed, body string
		want                        int
	}{
		{"first save", "0", "false", p, 200},
		{"stale version", "0", "false", p, 409},
		{"raise", "1", "false", raised, 428},
		{"raise, confirmed", "1", "true", raised, 200},
		{"exponent", "2", "true", strings.Replace(p, `"5000000"`, `"1e999999999"`, 1), 422},
		{"unknown step", "2", "true", strings.Replace(p, `"paper"`, `"apply"`, 1), 422},
	} {
		if got := put(c.base, c.confirmed, c.body); got != c.want {
			t.Errorf("%s = %d, want %d", c.name, got, c.want)
		}
	}
	var h struct{ Revisions []struct{ Version int } }
	if err := json.NewDecoder(do(t, "GET", url+"/history", auth, "").Body).Decode(&h); err != nil || len(h.Revisions) != 2 || h.Revisions[0].Version != 2 {
		t.Errorf("history: %+v, %v", h, err)
	}
}
