package httpapi

import (
	"context"
	"net/http"
	"strings"

	"github.com/danielgtaylor/huma/v2"

	"github.com/1ncarnati0n/PBai_backEnd/internal/app"
)

type AlertsOutput struct {
	Body app.AlertsView
}

type RiskOutput struct {
	Body app.RiskView
}

type readAlertsInput struct {
	Body struct {
		IDs []string `json:"ids" maxItems:"100" doc:"Alerts the user has seen"`
	}
}

func registerAlerts(api huma.API, d Deps) {
	huma.Register(api, huma.Operation{
		OperationID: "listAlerts", Method: http.MethodGet, Path: "/api/v1/alerts",
		Summary: "What the server noticed about the user's own rules and its daily record", Tags: []string{"alerts"},
	}, func(ctx context.Context, _ *struct{}) (*AlertsOutput, error) {
		v, err := d.Alerts.List(ctx)
		if err != nil {
			return nil, problem(ctx, err)
		}
		return &AlertsOutput{Body: v}, nil
	})

	huma.Register(api, huma.Operation{
		OperationID: "readAlerts", Method: http.MethodPost, Path: "/api/v1/alerts/read",
		Summary: "Mark alerts as read; they stay listed", Tags: []string{"alerts"}, DefaultStatus: http.StatusOK,
	}, func(ctx context.Context, in *readAlertsInput) (*AlertsOutput, error) {
		v, err := d.Alerts.Read(ctx, in.Body.IDs)
		if err != nil {
			return nil, problem(ctx, err)
		}
		return &AlertsOutput{Body: v}, nil
	})

	huma.Register(api, huma.Operation{
		OperationID: "getRisk", Method: http.MethodGet, Path: "/api/v1/accounts/{account}/risk",
		Summary: "How far the account is below its highest point, and how much it moves, without deposits", Tags: []string{"portfolio"},
	}, func(ctx context.Context, in *accountInput) (*RiskOutput, error) {
		v, err := d.Risk.Get(ctx, in.Account)
		if err != nil {
			return nil, problem(ctx, err)
		}
		return &RiskOutput{Body: v}, nil
	})
}

// recheck tells the watcher after any request that may have changed what the
// alerts are judged on: a new record, or one of the user's rules.
func recheck(tell func()) func(http.Handler) http.Handler {
	return func(next http.Handler) http.Handler {
		return http.HandlerFunc(func(w http.ResponseWriter, r *http.Request) {
			next.ServeHTTP(w, r)
			if tell == nil || r.Method == http.MethodGet {
				return
			}
			for _, p := range []string{"accounts/", "principles", "concentration-limits", "classifications/", "underlyings/"} {
				if strings.HasPrefix(r.URL.Path, "/api/v1/"+p) && !strings.HasSuffix(r.URL.Path, "/preview") {
					tell()
					return
				}
			}
		})
	}
}
