package httpapi

import (
	"context"
	"encoding/json"
	"errors"
	"io"
	"log/slog"
	"net/http"
	"net/http/httptest"
	"path/filepath"
	"strings"
	"testing"

	"github.com/1ncarnati0n/PBai_backEnd/internal/agent"
	agentmock "github.com/1ncarnati0n/PBai_backEnd/internal/agent/mock"
	"github.com/1ncarnati0n/PBai_backEnd/internal/app"
	"github.com/1ncarnati0n/PBai_backEnd/internal/marketdata/mock"
	papersmock "github.com/1ncarnati0n/PBai_backEnd/internal/papers/mock"
	"github.com/1ncarnati0n/PBai_backEnd/internal/storage/sqlite"
	"github.com/1ncarnati0n/PBai_backEnd/internal/workspace"
)

const (
	token  = "test-token"
	origin = "http://localhost:5173"
)

func newServer(t *testing.T) *httptest.Server {
	t.Helper()
	db, v, err := sqlite.Open(context.Background(), filepath.Join(t.TempDir(), "mock", "pbai.db"))
	if err != nil {
		t.Fatal(err)
	}
	t.Cleanup(func() { db.Close() })
	store, err := sqlite.NewStore(context.Background(), db, "mock")
	if err != nil {
		t.Fatal(err)
	}
	portfolio := app.NewPortfolio(mock.New(), store)
	if err := portfolio.RegisterAccounts(context.Background()); err != nil {
		t.Fatal(err)
	}
	securities := app.NewSecurities(mock.New(), mock.New(), store)
	principles := app.NewPrinciples(store, portfolio)
	ledger := app.NewLedger(mock.New(), portfolio, securities)
	targets, risk := app.NewTargets(store, portfolio, principles), app.NewRisk(ledger)
	alerts := app.NewAlerts(store, portfolio, targets, principles, risk)
	recheck := func() { // at once, so that a test sees what came of it
		accounts, _ := portfolio.Accounts(context.Background())
		for _, a := range accounts {
			if err := alerts.Check(context.Background(), a.ID); err != nil && !errors.Is(err, app.ErrNotFound) {
				t.Error(err)
			}
		}
	}
	backtests := app.NewBacktests(store, mock.New())
	strategies := app.NewStrategies(store, backtests, principles, alerts, mock.New())
	returns, profiles, learning := app.NewReturns(ledger, store), app.NewProfiles(store), app.NewLearning(store, portfolio, principles, risk, backtests)
	research := app.NewResearch(store, papersmock.New(), backtests, slog.New(slog.DiscardHandler))
	helper := agent.New(store, agent.Sources{Portfolio: portfolio, Targets: targets, Returns: returns, Risk: risk, Principles: principles,
		Alerts: alerts, Strategies: strategies, Backtests: backtests, Learning: learning, Profiles: profiles, Research: research}, agentmock.New(), slog.New(slog.DiscardHandler))
	t.Cleanup(helper.Close)
	h := NewHandler(Deps{Research: research, Learning: learning, Agent: helper, Risk: risk, Alerts: alerts, Backtests: backtests, Strategies: strategies, Recheck: recheck, Version: "test", Source: "mock", SchemaVersion: v, Workspaces: workspace.NewService(db), Portfolio: portfolio, Charts: app.NewCharts(mock.New(), store, "mock"), Lines: app.NewLines(store), Securities: securities, Ledger: ledger, Returns: returns, Profiles: profiles, Principles: principles, Targets: targets}, token, []string{origin})
	srv := httptest.NewServer(h)
	t.Cleanup(srv.Close)
	return srv
}

func do(t *testing.T, method, url, auth, body string) *http.Response {
	t.Helper()
	req, _ := http.NewRequest(method, url, strings.NewReader(body))
	if auth != "" {
		req.Header.Set("Authorization", auth)
	}
	if body != "" {
		req.Header.Set("Content-Type", "application/json")
	}
	req.Header.Set("Origin", origin)
	res, err := http.DefaultClient.Do(req)
	if err != nil {
		t.Fatal(err)
	}
	t.Cleanup(func() { res.Body.Close() })
	return res
}

func TestHealth(t *testing.T) {
	srv := newServer(t)
	res := do(t, "GET", srv.URL+"/api/v1/health", "Bearer "+token, "")
	if res.StatusCode != 200 {
		t.Fatalf("status = %d", res.StatusCode)
	}
	var body struct {
		Source        string `json:"source"`
		SchemaVersion int64  `json:"schemaVersion"`
	}
	json.NewDecoder(res.Body).Decode(&body)
	if body.Source != "mock" || body.SchemaVersion < 1 {
		t.Fatalf("body = %+v", body)
	}
	if got := res.Header.Get("Access-Control-Allow-Origin"); got != origin {
		t.Fatalf("ACAO = %q", got)
	}
}

func TestErrorsAreProblemJSON(t *testing.T) {
	srv := newServer(t)
	for _, tc := range []struct {
		name, path, auth string
		status           int
	}{
		{"no token", "/api/v1/health", "", 401},
		{"wrong token", "/api/v1/health", "Bearer nope", 401},
		{"unknown path", "/api/v1/nope", "Bearer " + token, 404},
		{"unsaved workspace", "/api/v1/workspaces/default", "Bearer " + token, 404},
		{"bad workspace id", "/api/v1/workspaces/Bad_ID", "Bearer " + token, 422},
	} {
		t.Run(tc.name, func(t *testing.T) {
			res := do(t, "GET", srv.URL+tc.path, tc.auth, "")
			if res.StatusCode != tc.status {
				t.Fatalf("status = %d, want %d", res.StatusCode, tc.status)
			}
			if ct := res.Header.Get("Content-Type"); ct != "application/problem+json" {
				t.Fatalf("content-type = %q", ct)
			}
		})
	}
}

func TestPreflightNeedsNoToken(t *testing.T) {
	srv := newServer(t)
	req, _ := http.NewRequest("OPTIONS", srv.URL+"/api/v1/workspaces/default", nil)
	req.Header.Set("Origin", origin)
	req.Header.Set("Access-Control-Request-Method", "PUT")
	req.Header.Set("Access-Control-Request-Headers", "authorization, content-type")
	res, err := http.DefaultClient.Do(req)
	if err != nil {
		t.Fatal(err)
	}
	res.Body.Close()
	if res.StatusCode != 204 || res.Header.Get("Access-Control-Allow-Origin") != origin {
		t.Fatalf("status = %d, ACAO = %q", res.StatusCode, res.Header.Get("Access-Control-Allow-Origin"))
	}

	// An origin that is not allowed gets no CORS headers, so the browser blocks it.
	req.Header.Set("Origin", "http://evil.example")
	res, err = http.DefaultClient.Do(req)
	if err != nil {
		t.Fatal(err)
	}
	res.Body.Close()
	if got := res.Header.Get("Access-Control-Allow-Origin"); got != "" {
		t.Fatalf("ACAO for foreign origin = %q", got)
	}
}

func TestWorkspaceRoundTrip(t *testing.T) {
	srv := newServer(t)
	url := srv.URL + "/api/v1/workspaces/default"
	res := do(t, "PUT", url, "Bearer "+token, `{"schemaVersion":1,"layout":{"grid":{"root":{"type":"branch"}},"panels":{"a":{"id":"a"}}}}`)
	if res.StatusCode != 200 {
		b, _ := io.ReadAll(res.Body)
		t.Fatalf("put status = %d %s", res.StatusCode, b)
	}
	res = do(t, "GET", url, "Bearer "+token, "")
	if res.StatusCode != 200 {
		t.Fatalf("get status = %d", res.StatusCode)
	}
	var body struct {
		SchemaVersion int `json:"schemaVersion"`
		Layout        struct {
			Panels map[string]any `json:"panels"`
		} `json:"layout"`
	}
	json.NewDecoder(res.Body).Decode(&body)
	if body.SchemaVersion != 1 || body.Layout.Panels["a"] == nil {
		t.Fatalf("body = %+v", body)
	}
}

func TestPortfolio(t *testing.T) {
	srv := newServer(t)
	res := do(t, "GET", srv.URL+"/api/v1/portfolio", "Bearer "+token, "")
	if res.StatusCode != 200 {
		t.Fatalf("status = %d", res.StatusCode)
	}
	var body struct {
		Source   string `json:"source"`
		TotalKRW string `json:"totalKrw"`
		Quality  struct {
			TotalsComplete bool `json:"totalsComplete"`
		} `json:"quality"`
		Holdings []struct {
			Code       string `json:"code"`
			AssetClass string `json:"assetClass"`
		} `json:"holdings"`
	}
	if err := json.NewDecoder(res.Body).Decode(&body); err != nil {
		t.Fatal(err)
	}
	// Money is a decimal string on the wire, not a JSON number.
	if body.Source != "mock" || body.TotalKRW == "" || !body.Quality.TotalsComplete || len(body.Holdings) != 8 || body.Holdings[0].AssetClass == "" {
		t.Fatalf("body = %+v", body)
	}
}

// call sends one authorised request, checks the status and decodes the body.
func call[T any](t *testing.T, method, url, body string, status int) T {
	t.Helper()
	res := do(t, method, url, "Bearer "+token, body)
	b, _ := io.ReadAll(res.Body)
	if res.StatusCode != status {
		t.Fatalf("%s %s = %d, want %d: %s", method, url, res.StatusCode, status, b)
	}
	var v T
	if len(b) > 0 {
		if err := json.Unmarshal(b, &v); err != nil {
			t.Fatal(err)
		}
	}
	return v
}

func TestSnapshotFlow(t *testing.T) {
	type view struct {
		SnapshotID       string           `json:"snapshotId"`
		Assumptions      []map[string]any `json:"assumptions"`
		CurrencyExposure struct {
			USD string `json:"usdEffectivePct"`
		} `json:"currencyExposure"`
	}
	type accounts struct {
		Accounts []struct{ ID string } `json:"accounts"`
	}
	base := newServer(t).URL + "/api/v1"
	acc := base + "/accounts/" + call[accounts](t, "GET", base+"/accounts", "", 200).Accounts[0].ID

	call[any](t, "GET", acc+"/analytics/latest", "", 404) // reading never captures
	taken := call[view](t, "POST", acc+"/snapshots", "", 201)
	snap := base + "/snapshots/" + taken.SnapshotID + "/analytics"
	expect := func(step string, v view, usd string) {
		t.Helper()
		if v.SnapshotID != taken.SnapshotID || v.CurrencyExposure.USD != usd {
			t.Errorf("%s: %+v, want %s on %s", step, v, usd, taken.SnapshotID)
		}
	}
	expect("captured", taken, "70.58")
	expect("latest", call[view](t, "GET", acc+"/analytics/latest", "", 200), "70.58")
	expect("portfolio reads the stored one", call[view](t, "GET", base+"/portfolio", "", 200), "70.58")

	hedged := `"assetClass":"kr_listed_global_etf","fxExposure":"krw_hedged_global"`
	expect("assumed", call[view](t, "POST", snap, `{"assumptions":[{"market":"KR","code":"360750",`+hedged+`}]}`, 200), "53.59")
	expect("without", call[view](t, "GET", snap, "", 200), "70.58")

	key := base + "/classifications/KR/360750"
	call[any](t, "PUT", key, `{"assetClass":"us_etf","fxExposure":"usd_direct"}`, 422)
	call[any](t, "PUT", key, "{"+hedged+"}", 200)
	expect("manual", call[view](t, "GET", snap, "", 200), "53.59")
	call[any](t, "DELETE", key, "", 204)
	call[any](t, "DELETE", key, "", 404)
	call[any](t, "GET", base+"/snapshots/nope/analytics", "", 404)
	call[any](t, "POST", base+"/accounts/nope/snapshots", "", 404)
}

func TestUnexpectedErrorTextStaysInTheLog(t *testing.T) {
	err := problem(context.Background(), errors.New("account 12345678901"))
	b, _ := json.Marshal(err)
	if !strings.Contains(string(b), `"status":500`) || strings.Contains(string(b), "12345678901") {
		t.Fatalf("body = %s", b)
	}
}
