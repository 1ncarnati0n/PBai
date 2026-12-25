package httpapi

import (
	"encoding/json"
	"strings"
	"testing"

	"github.com/go-chi/chi/v5"
)

func TestChartRoundTrip(t *testing.T) {
	srv := newServer(t)
	auth, base := "Bearer "+token, srv.URL+"/api/v1/charts/KR/379810"
	if res := do(t, "GET", base+"/latest", auth, ""); res.StatusCode != 404 {
		t.Fatalf("before a capture: %d", res.StatusCode)
	}
	if res := do(t, "POST", base+"/bar-sets", auth, ""); res.StatusCode != 201 {
		t.Fatalf("capture: %d", res.StatusCode)
	}
	res := do(t, "GET", base+"/latest", auth, "")
	var v struct {
		BarSetID string `json:"barSetId"`
		Bars     []struct {
			Close string `json:"close"`
		} `json:"bars"`
		SMA []struct {
			Window int       `json:"window"`
			Values []*string `json:"values"`
		} `json:"sma"`
	}
	if err := json.NewDecoder(res.Body).Decode(&v); err != nil {
		t.Fatal(err)
	}
	if len(v.Bars) != 90 || v.Bars[89].Close != "16100" || len(v.SMA) != 3 {
		t.Fatalf("chart = %d bars, %d lines", len(v.Bars), len(v.SMA))
	}
	for _, line := range v.SMA {
		if len(line.Values) != 90 || line.Values[0] != nil {
			t.Errorf("SMA%d: %d values, first %v", line.Window, len(line.Values), line.Values[0])
		}
		if line.Window == 120 { // longer than the series: all warm-up
			for _, x := range line.Values {
				if x != nil {
					t.Fatalf("SMA120 has %s", *x)
				}
			}
		}
	}
	if res := do(t, "GET", srv.URL+"/api/v1/bar-sets/"+v.BarSetID+"/chart", auth, ""); res.StatusCode != 200 {
		t.Errorf("by id: %d", res.StatusCode)
	}
	if res := do(t, "POST", srv.URL+"/api/v1/charts/KR/999999/bar-sets", auth, ""); res.StatusCode != 404 {
		t.Errorf("unknown symbol: %d", res.StatusCode)
	}
	if res := do(t, "GET", srv.URL+"/api/v1/charts/JP/7203/latest", auth, ""); res.StatusCode != 422 {
		t.Errorf("unknown market: %d", res.StatusCode)
	}
}

func TestCompareRoundTrip(t *testing.T) {
	srv := newServer(t)
	auth, url := "Bearer "+token, srv.URL+"/api/v1/compare?security=KR:379810&security=US:VOO"
	var v struct {
		From    string                  `json:"from"`
		Missing []struct{ Code string } `json:"missing"`
		Items   []struct {
			Code      string    `json:"code"`
			ReturnPct string    `json:"returnPct"`
			FirstDate string    `json:"firstDate"`
			Values    []*string `json:"values"`
		} `json:"items"`
	}
	read := func() {
		t.Helper()
		res := do(t, "GET", url, auth, "")
		if err := json.NewDecoder(res.Body).Decode(&v); err != nil || res.StatusCode != 200 {
			t.Fatal(res.StatusCode, err)
		}
	}
	if read(); len(v.Missing) != 2 {
		t.Fatalf("missing = %v", v.Missing)
	}
	for _, s := range []string{"KR/379810", "US/VOO"} {
		do(t, "POST", srv.URL+"/api/v1/charts/"+s+"/bar-sets", auth, "")
	}
	if read(); len(v.Items) != 2 || v.From != v.Items[0].FirstDate || v.Items[1].Code != "VOO" || v.Items[1].ReturnPct == "" || *v.Items[1].Values[0] != "0" {
		t.Errorf("compare = %+v", v)
	}
	for _, bad := range []string{"", "?security=KR:379810&from=yesterday", "?security=JP:7203"} {
		if res := do(t, "GET", srv.URL+"/api/v1/compare"+bad, auth, ""); res.StatusCode != 422 {
			t.Errorf("%q: %d", bad, res.StatusCode)
		}
	}
}

func TestContractMarksWarmUpNullable(t *testing.T) {
	b, err := json.Marshal(NewAPI(chi.NewRouter(), Deps{}).OpenAPI().Components.Schemas.Map()["SMALine"])
	if err != nil || !strings.Contains(string(b), `"items":{"type":["string","null"]}`) {
		t.Errorf("SMALine = %s, %v", b, err)
	}
}

func TestChartIndicators(t *testing.T) {
	srv := newServer(t)
	auth, base := "Bearer "+token, srv.URL+"/api/v1/charts/KR/005930"
	if res := do(t, "POST", base+"/bar-sets?interval=week&indicator=bb:20:2&indicator=rsi", auth, ""); res.StatusCode != 201 {
		t.Fatalf("capture: %d", res.StatusCode)
	}
	var v struct {
		Interval   string           `json:"interval"`
		Bars       []map[string]any `json:"bars"`
		Indicators []struct {
			Key   string `json:"key"`
			Lines []struct {
				Values []*string `json:"values"`
			} `json:"lines"`
		} `json:"indicators"`
	}
	res := do(t, "GET", base+"/latest?interval=week&indicator=bb:20:2&indicator=rsi", auth, "")
	if err := json.NewDecoder(res.Body).Decode(&v); err != nil {
		t.Fatal(err)
	}
	if v.Interval != "week" || len(v.Bars) < 200 || len(v.Bars) > 202 || len(v.Indicators) != 2 || v.Indicators[1].Key != "rsi:14" || len(v.Indicators[0].Lines[0].Values) != len(v.Bars) {
		t.Errorf("%s: %d bars, %+v", v.Interval, len(v.Bars), v.Indicators)
	}
	for _, q := range []string{"interval=hour", "indicator=nope", "indicator=bb:0"} {
		if res := do(t, "GET", base+"/latest?"+q, auth, ""); res.StatusCode != 422 {
			t.Errorf("%s: %d", q, res.StatusCode)
		}
	}
	var list struct {
		Indicators []struct {
			ID     string `json:"id"`
			Params []any  `json:"params"`
			Levels []any  `json:"levels"`
		} `json:"indicators"`
	}
	res = do(t, "GET", srv.URL+"/api/v1/indicators", auth, "")
	if err := json.NewDecoder(res.Body).Decode(&list); err != nil || len(list.Indicators) < 20 {
		t.Fatalf("%d indicators, %v", len(list.Indicators), err)
	}
	for _, d := range list.Indicators {
		if d.Params == nil || d.Levels == nil {
			t.Errorf("%s has a null list", d.ID)
		}
	}
}
