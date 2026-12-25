package httpapi

import (
	"testing"

	"github.com/1ncarnati0n/PBai_backEnd/internal/app"
)

func TestReturnsOverHTTP(t *testing.T) {
	srv := newServer(t)
	p := call[app.PortfolioView](t, "GET", srv.URL+"/api/v1/portfolio", "", 200)
	url := srv.URL + "/api/v1/accounts/" + p.AccountID + "/returns"
	if v := call[app.ReturnsView](t, "GET", url, "", 200); v.Return == nil || v.Benchmark != nil {
		t.Errorf("returns: %+v", v)
	}
	if v := call[app.ReturnsView](t, "GET", url+"?benchmark=069500", "", 200); v.Benchmark == nil || v.Benchmark.State != "needs_bars" {
		t.Errorf("benchmark: %+v", v.Benchmark)
	}
	call[struct{}](t, "GET", url+"?benchmark=KR:069500", "", 422)
	call[struct{}](t, "GET", srv.URL+"/api/v1/accounts/none/returns", "", 404)
	if v := call[app.RestView](t, "GET", srv.URL+"/api/v1/snapshots/"+p.SnapshotID+"/change/rest", "", 200); v.Decision.State != "withheld" {
		t.Errorf("rest without a baseline: %+v", v)
	}
	call[struct{}](t, "GET", srv.URL+"/api/v1/snapshots/none/change/rest", "", 404)
}
