package httpapi

import (
	"encoding/json"
	"testing"

	"github.com/1ncarnati0n/PBai_backEnd/internal/app"
)

func TestBacktestsOverHTTP(t *testing.T) {
	srv := newServer(t)
	url := srv.URL + "/api/v1/backtests"
	if v := call[app.BacktestDataView](t, "GET", srv.URL+"/api/v1/backtest-data", "", 200); v.Assets == nil || len(v.Assets) != 0 {
		t.Errorf("before the download: %+v", v)
	}
	d := call[app.BacktestDataView](t, "POST", srv.URL+"/api/v1/backtest-data/refresh", "", 200)
	if len(d.Assets) != 4 || len(d.Sources) != 5 || d.Sources[0].Provider != "mock" {
		t.Fatalf("%+v", d)
	}
	body, err := json.Marshal(d.Defaults)
	if err != nil {
		t.Fatal(err)
	}
	v := call[app.BacktestView](t, "POST", url, string(body), 201)
	if got := call[app.BacktestView](t, "GET", url+"/"+v.ID, "", 200); got.Runs[0].AfterTax != v.Runs[0].AfterTax && !got.Runs[0].AfterTax.CAGRPct.Equal(v.Runs[0].AfterTax.CAGRPct) {
		t.Errorf("%+v", got.Runs[0].AfterTax)
	}
	if l := call[app.BacktestsView](t, "GET", url, "", 200); len(l.Items) != 1 || l.Tries != 1 {
		t.Errorf("%+v", l)
	}
	d.Defaults.StartKRW = d.Defaults.StartKRW.Neg()
	body, _ = json.Marshal(d.Defaults)
	call[map[string]any](t, "POST", url, string(body), 422)
	call[map[string]any](t, "GET", url+"/none", "", 404)
}
