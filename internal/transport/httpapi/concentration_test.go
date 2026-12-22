package httpapi

import (
	"encoding/json"
	"testing"

	"github.com/1ncarnati0n/PBai_backEnd/internal/app"
)

func TestConcentrationLimits(t *testing.T) {
	srv := newServer(t)
	auth, url := "Bearer "+token, srv.URL+"/api/v1/concentration-limits"
	view := func() app.PortfolioView {
		t.Helper()
		var p app.PortfolioView
		if err := json.NewDecoder(do(t, "GET", srv.URL+"/api/v1/portfolio", auth, "").Body).Decode(&p); err != nil {
			t.Fatal(err)
		}
		return p
	}
	send := func(method, url, body string, want int) {
		t.Helper()
		if res := do(t, method, url, auth, body); res.StatusCode != want {
			t.Errorf("%s %s %s = %d, want %d", method, url, body, res.StatusCode, want)
		}
	}
	if c := view().Concentration; c.State != "no_limits" {
		t.Errorf("before any limit: %+v", c)
	}
	for _, body := range []string{
		`{"underlying":"default","maxPct":"0"}`, `{"underlying":"default","maxPct":"501"}`, `{"underlying":"default","maxPct":"-5"}`,
		`{"underlying":"default","maxPct":"abc"}`, `{"underlying":"nonsense","maxPct":"5"}`,
	} {
		send("PUT", url, body, 422)
	}
	send("PUT", url, `{"underlying":"default","maxPct":"30"}`, 204)
	if c := view().Concentration; c.State != "checked" || len(c.Breaches) != 1 || c.Breaches[0].Label != "S&P 500" {
		t.Errorf("default 30: %+v", c)
	}
	send("PUT", url, `{"underlying":"sp500","maxPct":"40.5"}`, 204)
	send("PUT", url, `{"underlying":"US:NVDA","maxPct":"5"}`, 204)
	if c := view().Concentration; len(c.Breaches) != 1 || c.Breaches[0].Underlying != "US:NVDA" || len(c.Limits) != 2 {
		t.Errorf("own limits: %+v", c)
	}
	send("DELETE", url+"?underlying=US%3ANVDA", "", 204)
	send("DELETE", url+"?underlying=US%3ANVDA", "", 404)
	if c := view().Concentration; len(c.Breaches) != 0 || c.State != "checked" {
		t.Errorf("after removing: %+v", c)
	}
}
