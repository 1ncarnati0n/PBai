package httpapi

import (
	"encoding/json"
	"testing"

	"github.com/1ncarnati0n/PBai_backEnd/internal/app"
)

func TestSnapshotChange(t *testing.T) {
	srv := newServer(t)
	auth := "Bearer " + token
	read := func(method, path string, want int, out any) {
		t.Helper()
		res := do(t, method, srv.URL+path, auth, "")
		if res.StatusCode != want {
			t.Fatalf("%s %s = %d, want %d", method, path, res.StatusCode, want)
		}
		if out != nil {
			if err := json.NewDecoder(res.Body).Decode(out); err != nil {
				t.Fatal(err)
			}
		}
	}
	var a, b app.PortfolioView
	var c app.ChangeView
	read("GET", "/api/v1/portfolio", 200, &a)
	read("GET", "/api/v1/snapshots/"+a.SnapshotID+"/change", 200, &c)
	if c.State != "no_baseline" || c.Change != nil {
		t.Errorf("one snapshot: %+v", c)
	}
	read("POST", "/api/v1/accounts/"+a.AccountID+"/snapshots", 201, &b)
	read("GET", "/api/v1/snapshots/"+b.SnapshotID+"/change?from="+a.SnapshotID, 200, &c)
	if c.State != "compared" || c.Change == nil || !c.Change.TotalKRW.IsZero() {
		t.Errorf("the same mock account twice: %+v", c)
	}
	read("GET", "/api/v1/snapshots/"+a.SnapshotID+"/change?from="+b.SnapshotID, 422, nil)
	read("GET", "/api/v1/snapshots/nope/change", 404, nil)
}
