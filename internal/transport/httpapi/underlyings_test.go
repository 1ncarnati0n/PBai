package httpapi

import (
	"encoding/json"
	"testing"
)

func TestUnderlyingRoundTrip(t *testing.T) {
	srv := newServer(t)
	auth := "Bearer " + token
	// Which group holds the code, and why.
	find := func(code string) (group, basis string) {
		t.Helper()
		var p struct {
			Underlyings struct {
				Groups []struct {
					ID      string `json:"id"`
					Members []struct {
						Code  string `json:"code"`
						Basis string `json:"basis"`
					} `json:"members"`
				} `json:"groups"`
			} `json:"underlyings"`
		}
		json.NewDecoder(do(t, "GET", srv.URL+"/api/v1/portfolio", auth, "").Body).Decode(&p)
		for _, g := range p.Underlyings.Groups {
			for _, m := range g.Members {
				if m.Code == code {
					return g.ID, m.Basis
				}
			}
		}
		return "", ""
	}
	expect := func(code, group, basis string) {
		t.Helper()
		if g, b := find(code); g != group || b != basis {
			t.Errorf("%s in %q by %q, want %q by %q", code, g, b, group, basis)
		}
	}
	expect("VOO", "sp500", "rule")
	expect("360750", "sp500", "rule")
	expect("NVDA", "US:NVDA", "self")

	url := srv.URL + "/api/v1/underlyings/US/"
	for _, c := range []struct {
		method, code, body string
		status             int
	}{
		{"PUT", "nvda", `{"underlying":"us_semiconductor"}`, 200},
		{"PUT", "NVDA", `{"underlying":"nonsense"}`, 422},
	} {
		if res := do(t, c.method, url+c.code, auth, c.body); res.StatusCode != c.status {
			t.Errorf("%s %s %s = %d", c.method, c.code, c.body, res.StatusCode)
		}
	}
	expect("NVDA", "us_semiconductor", "manual")
	if res := do(t, "DELETE", url+"NVDA", auth, ""); res.StatusCode != 204 {
		t.Errorf("delete = %d", res.StatusCode)
	}
	if res := do(t, "DELETE", url+"NVDA", auth, ""); res.StatusCode != 404 {
		t.Errorf("delete again = %d", res.StatusCode)
	}
	expect("NVDA", "US:NVDA", "self")
}
