package httpapi

import (
	"encoding/json"
	"testing"

	"github.com/1ncarnati0n/PBai_backEnd/internal/app"
)

func TestLedgerOverHTTP(t *testing.T) {
	srv := newServer(t)
	auth := "Bearer " + token
	var p app.PortfolioView
	if err := json.NewDecoder(do(t, "GET", srv.URL+"/api/v1/portfolio", auth, "").Body).Decode(&p); err != nil {
		t.Fatal(err)
	}
	res := do(t, "GET", srv.URL+"/api/v1/accounts/"+p.AccountID+"/ledger", auth, "")
	var v app.LedgerView
	if err := json.NewDecoder(res.Body).Decode(&v); err != nil || res.StatusCode != 200 || len(v.Entries) != 17 || v.Gain.GainKRW == nil {
		t.Errorf("ledger = %d %+v, %v", res.StatusCode, v, err)
	}
	if res := do(t, "GET", srv.URL+"/api/v1/accounts/none/ledger", auth, ""); res.StatusCode != 404 {
		t.Errorf("unknown account = %d", res.StatusCode)
	}
}
