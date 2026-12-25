package httpapi

import (
	"encoding/json"
	"testing"

	"github.com/shopspring/decimal"

	"github.com/1ncarnati0n/PBai_backEnd/internal/app"
	"github.com/1ncarnati0n/PBai_backEnd/internal/domain"
)

func TestStrategiesOverHTTP(t *testing.T) {
	srv := newServer(t)
	url := srv.URL + "/api/v1/strategies"
	if v := call[app.StrategiesView](t, "GET", url, "", 200); v.Items == nil || len(v.Items) != 0 || v.Current != "" {
		t.Errorf("%+v", v)
	}
	spec := call[app.BacktestDataView](t, "GET", srv.URL+"/api/v1/backtest-data", "", 200).Defaults
	body, err := json.Marshal(domain.StrategyCard{Name: "섞기", Hypothesis: "덜 흔들린다", Reason: "goal", Spec: spec, MaxDrawdownPct: decimal.NewFromInt(90), MaxLagPct: decimal.NewFromInt(9)})
	if err != nil {
		t.Fatal(err)
	}
	card := string(body)
	call[map[string]any](t, "POST", url, card, 422) // no history yet
	call[app.BacktestDataView](t, "POST", srv.URL+"/api/v1/backtest-data/refresh", "", 200)
	v := call[app.StrategiesView](t, "POST", url, card, 200)
	x := v.Items[0]
	if x.State != "paper" || x.Paper.Ready || len(x.Paper.Checks) != 5 || x.Log == nil {
		t.Fatalf("%s %q %+v", x.State, v.Notice, x.Paper)
	}
	one := url + "/" + x.ID
	call[map[string]any](t, "POST", one+"/test", "", 409)
	call[map[string]any](t, "POST", one+"/paper", "", 409)
	call[map[string]any](t, "POST", one+"/approve", `{"current":"","sharePct":"10","note":"n","confirmed":true}`, 422)
	call[map[string]any](t, "POST", url+"/revert", `{"current":"`+x.ID+`","note":"n"}`, 409)
	call[map[string]any](t, "POST", url+"/none/drop", `{"note":"n"}`, 404)
	if v = call[app.StrategiesView](t, "POST", one+"/drop", `{"note":"그만"}`, 200); v.Items[0].State != "dropped" || v.Items[0].Paper == nil {
		t.Errorf("%+v", v.Items[0])
	}
}
