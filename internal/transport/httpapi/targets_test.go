package httpapi

import (
	"testing"

	"github.com/1ncarnati0n/PBai_backEnd/internal/app"
)

func TestTargetsOverHTTP(t *testing.T) {
	srv := newServer(t)
	acc := call[app.PortfolioView](t, "GET", srv.URL+"/api/v1/portfolio", "", 200).AccountID
	url := srv.URL + "/api/v1/accounts/" + acc + "/targets"
	if v := call[app.TargetsView](t, "GET", url, "", 200); v.Version != 0 || v.Lines == nil {
		t.Errorf("before a save: %+v", v)
	}
	body := `{"baseVersion":0,"confirmed":false,"targets":{"bandPct":"5","lines":[{"id":"sp500","pct":"60"},{"id":"cash","pct":"40"}]}}`
	if v := call[app.TargetsView](t, "PUT", url, body, 200); v.Version != 1 || len(v.Lines) < 3 {
		t.Errorf("saved: %+v", v)
	}
	call[struct{}](t, "PUT", url, body, 409)
	if v := call[app.ContributionView](t, "GET", url+"/contribution?amountKrw=1000000", "", 200); v.Source != "deposit" || v.Contribution == nil || len(v.Contribution.Buys) != 1 {
		t.Errorf("contribution: %+v", v)
	}
	call[struct{}](t, "GET", url+"/contribution?amountKrw=-5", "", 422)
	call[struct{}](t, "GET", url+"/contribution", "", 422)
	call[struct{}](t, "GET", srv.URL+"/api/v1/accounts/none/targets", "", 404)
}
