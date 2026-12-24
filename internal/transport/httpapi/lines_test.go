package httpapi

import (
	"encoding/json"
	"fmt"
	"net/http"
	"testing"
)

func TestLinesRoundTrip(t *testing.T) {
	srv := newServer(t)
	auth, base := "Bearer "+token, srv.URL+"/api/v1/charts/KR/005930"
	var chart struct {
		BarSetID string                  `json:"barSetId"`
		Bars     []struct{ Date string } `json:"bars"`
	}
	if err := json.NewDecoder(do(t, "POST", base+"/bar-sets", auth, "").Body).Decode(&chart); err != nil {
		t.Fatal(err)
	}
	type lines struct {
		Lines []struct {
			ID     string                         `json:"id"`
			Points []struct{ Date, Price string } `json:"points"`
		} `json:"lines"`
	}
	read := func(res *http.Response, status int) (v lines) {
		t.Helper()
		if err := json.NewDecoder(res.Body).Decode(&v); err != nil || res.StatusCode != status {
			t.Fatal(res.StatusCode, err)
		}
		return v
	}
	body := func(kind, points string) string {
		return fmt.Sprintf(`{"barSetId":%q,"kind":%q,"points":[%s]}`, chart.BarSetID, kind, points)
	}
	at := func(i int, price string) string {
		return fmt.Sprintf(`{"date":%q,"price":%q}`, chart.Bars[i].Date, price)
	}
	if v := read(do(t, "GET", base+"/lines", auth, ""), 200); len(v.Lines) != 0 {
		t.Fatalf("at first: %+v", v)
	}
	read(do(t, "POST", base+"/lines", auth, body("horizontal", at(10, "72000"))), 201)
	v := read(do(t, "POST", base+"/lines", auth, body("trend", at(10, "70000")+","+at(20, "71000.5"))), 201)
	if len(v.Lines) != 2 || v.Lines[1].Points[1].Price != "71000.5" || v.Lines[1].Points[0].Date != chart.Bars[10].Date {
		t.Fatalf("drawn: %+v", v)
	}
	one := base + "/lines/" + v.Lines[0].ID
	if v := read(do(t, "PUT", one, auth, body("horizontal", at(12, "73000"))), 200); v.Lines[0].Points[0].Price != "73000" {
		t.Errorf("moved: %+v", v)
	}
	if res := do(t, "PUT", one, auth, body("trend", at(1, "1")+","+at(2, "2"))); res.StatusCode != 404 {
		t.Errorf("another kind: %d", res.StatusCode)
	}
	if res := do(t, "POST", base+"/lines", auth, body("trend", at(10, "70000"))); res.StatusCode != 422 {
		t.Errorf("one point: %d", res.StatusCode)
	}
	if v := read(do(t, "DELETE", one, auth, ""), 200); len(v.Lines) != 1 {
		t.Errorf("deleted: %+v", v)
	}
	if res := do(t, "DELETE", one, auth, ""); res.StatusCode != 404 {
		t.Errorf("deleted twice: %d", res.StatusCode)
	}
}
