package httpapi

import (
	"encoding/json"
	"testing"

	"github.com/1ncarnati0n/PBai_backEnd/internal/app"
)

func TestWatchlistRoundTrip(t *testing.T) {
	srv := newServer(t)
	auth, list := "Bearer "+token, srv.URL+"/api/v1/watchlist"
	items := func(method, url string, status int) []WatchItemBody {
		t.Helper()
		res := do(t, method, url, auth, "")
		if res.StatusCode != status {
			t.Fatalf("%s %s = %d, want %d", method, url, res.StatusCode, status)
		}
		var body struct {
			Items []WatchItemBody `json:"items"`
		}
		json.NewDecoder(res.Body).Decode(&body)
		return body.Items
	}
	if got := items("GET", list, 200); got == nil || len(got) != 0 {
		t.Errorf("empty list = %v, want []", got)
	}
	if got := items("PUT", list+"/US/spy", 200); len(got) != 1 || got[0].Code != "SPY" || got[0].Name != "SPDR S&P 500 ETF" {
		t.Errorf("after adding = %+v", got)
	}
	items("PUT", list+"/US/NOPE", 404)
	var quotes app.Quotes
	res := do(t, "POST", list+"/quotes", auth, "")
	json.NewDecoder(res.Body).Decode(&quotes)
	if res.StatusCode != 200 || len(quotes.Quotes) != 1 || quotes.Quotes[0].Last.String() != "590.2" || quotes.Quotes[0].ChangeRatePct == nil {
		t.Errorf("quotes = %d %+v", res.StatusCode, quotes)
	}
	var arranged struct {
		Groups []string        `json:"groups"`
		Items  []WatchItemBody `json:"items"`
	}
	res = do(t, "PUT", list, auth, `{"groups":["ETF","빈 묶음"],"items":[{"market":"US","code":"SPY","group":"ETF"}]}`)
	json.NewDecoder(res.Body).Decode(&arranged)
	if res.StatusCode != 200 || len(arranged.Groups) != 2 || arranged.Groups[1] != "빈 묶음" || arranged.Items[0].Group != "ETF" {
		t.Errorf("arranged = %d %+v", res.StatusCode, arranged)
	}
	if res := do(t, "PUT", list, auth, `{"items":[{"market":"US","code":"SPY"}]}`); res.StatusCode != 200 {
		t.Errorf("without groups = %d", res.StatusCode)
	}
	var recent struct {
		Closes    []string `json:"closes"`
		ReturnPct string   `json:"returnPct"`
	}
	res = do(t, "POST", srv.URL+"/api/v1/charts/US/SPY/recent", auth, "")
	json.NewDecoder(res.Body).Decode(&recent)
	if res.StatusCode != 200 || len(recent.Closes) != 63 || recent.ReturnPct == "" {
		t.Errorf("recent = %d %+v", res.StatusCode, recent)
	}
	if res := do(t, "GET", srv.URL+"/api/v1/charts/US/SPY/latest", auth, ""); res.StatusCode != 404 {
		t.Errorf("recent closes were stored: %d", res.StatusCode)
	}
	if got := items("DELETE", list+"/US/SPY", 200); len(got) != 0 {
		t.Errorf("after removing = %+v", got)
	}
	items("DELETE", list+"/US/SPY", 404)

	res = do(t, "GET", srv.URL+"/api/v1/securities?q=naver", auth, "")
	var found struct {
		Total   int `json:"total"`
		Matches []struct {
			Code string `json:"code"`
		} `json:"matches"`
	}
	json.NewDecoder(res.Body).Decode(&found)
	if res.StatusCode != 200 || found.Total != 1 || found.Matches[0].Code != "035420" {
		t.Errorf("search = %d %+v", res.StatusCode, found)
	}
	if res := do(t, "GET", srv.URL+"/api/v1/securities", auth, ""); res.StatusCode != 422 {
		t.Errorf("no query = %d", res.StatusCode)
	}
}
