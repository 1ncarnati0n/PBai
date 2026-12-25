package httpapi

import (
	"testing"

	"github.com/1ncarnati0n/PBai_backEnd/internal/app"
)

func TestAlertsOverHTTP(t *testing.T) {
	srv := newServer(t)
	p := call[app.PortfolioView](t, "GET", srv.URL+"/api/v1/portfolio", "", 200)
	url := srv.URL + "/api/v1/alerts"
	if v := call[app.AlertsView](t, "GET", url, "", 200); v.Alerts == nil || len(v.Alerts) != 0 || v.Unread != 0 {
		t.Errorf("nothing yet: %+v", v)
	}
	// Setting a rule is enough to have it checked.
	call[struct{}](t, "PUT", srv.URL+"/api/v1/concentration-limits", `{"underlying":"sp500","maxPct":"30"}`, 204)
	v := call[app.AlertsView](t, "GET", url, "", 200)
	if len(v.Alerts) != 1 || v.Unread != 1 || v.Alerts[0].Kind != "concentration" || v.Alerts[0].Subject != "sp500" {
		t.Fatalf("a broken limit: %+v", v)
	}
	if v = call[app.AlertsView](t, "POST", url+"/read", `{"ids":["`+v.Alerts[0].ID+`"]}`, 200); v.Unread != 0 || len(v.Alerts) != 1 || v.Alerts[0].ClosedAt != nil {
		t.Errorf("read, but not over: %+v", v)
	}
	if r := call[app.RiskView](t, "GET", srv.URL+"/api/v1/accounts/"+p.AccountID+"/risk", "", 200); r.Decision.State != "withheld" || r.Records != 1 || r.Risk != nil {
		t.Errorf("one day on record: %+v", r)
	}
	call[struct{}](t, "GET", srv.URL+"/api/v1/accounts/none/risk", "", 404)
}
