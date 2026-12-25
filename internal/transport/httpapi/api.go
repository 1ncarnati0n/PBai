// Package httpapi wires the REST API: chi routing, CORS, bearer auth and the
// Huma operations that the OpenAPI contract is generated from.
package httpapi

import (
	"context"
	"encoding/json"
	"net/http"
	"reflect"
	"time"

	"github.com/danielgtaylor/huma/v2"
	"github.com/danielgtaylor/huma/v2/adapters/humachi"
	"github.com/go-chi/chi/v5"
	"github.com/go-chi/chi/v5/middleware"
	"github.com/shopspring/decimal"

	"github.com/1ncarnati0n/PBai_backEnd/internal/agent"
	"github.com/1ncarnati0n/PBai_backEnd/internal/app"
	"github.com/1ncarnati0n/PBai_backEnd/internal/workspace"
)

// Deps are what the handlers call. The OpenAPI exporter passes a zero value:
// it only needs the operations registered, never run.
type Deps struct {
	Version       string
	Source        string
	SchemaVersion int64
	Workspaces    *workspace.Service
	Portfolio     *app.Portfolio
	Charts        *app.Charts
	Lines         *app.Lines
	Securities    *app.Securities
	Principles    *app.Principles
	Ledger        *app.Ledger
	Profiles      *app.Profiles
	Targets       *app.Targets
	Returns       *app.Returns
	Risk          *app.Risk
	Alerts        *app.Alerts
	Backtests     *app.Backtests
	Strategies    *app.Strategies
	Learning      *app.Learning
	Agent         *agent.Agent
	Research      *app.Research
	// Recheck is told that something the alerts depend on may have changed; nil when nothing watches.
	Recheck func()
	// DailyCapture reports the job's state; nil when the job is off.
	DailyCapture func() app.DailyCaptureStatus
}

// NewAPI registers every operation on r. Both the server and the OpenAPI
// exporter call it, so the contract always matches what the server serves.
func NewAPI(r chi.Router, d Deps) huma.API {
	// Every list is sent as [] when empty, so the contract says so.
	huma.DefaultArrayNullable = false
	cfg := huma.DefaultConfig("PBai API", d.Version)
	// The contract ships as contracts/openapi.json; serve no docs or schema routes.
	cfg.OpenAPIPath, cfg.DocsPath, cfg.SchemasPath = "", "", ""
	cfg.CreateHooks = nil
	cfg.Components.SecuritySchemes = map[string]*huma.SecurityScheme{
		"bearer": {Type: "http", Scheme: "bearer"},
	}
	cfg.Security = []map[string][]string{{"bearer": {}}}
	// Money travels as decimal strings, which is how decimal.Decimal marshals.
	cfg.Components.Schemas.RegisterTypeAlias(reflect.TypeFor[decimal.Decimal](), reflect.TypeFor[string]())
	api := humachi.New(r, cfg)
	register(api, d)
	registerPortfolio(api, d)
	registerCharts(api, d)
	registerLines(api, d)
	registerSecurities(api, d)
	registerPrinciples(api, d)
	registerProfile(api, d)
	registerTargets(api, d)
	registerReturns(api, d)
	registerAlerts(api, d)
	registerBacktests(api, d)
	registerStrategies(api, d)
	registerLearning(api, d)
	registerAgent(api, d)
	registerResearch(api, d)
	return api
}

// NewHandler is the full HTTP stack: CORS, then auth, then the API.
func NewHandler(d Deps, token string, allowedOrigins []string) http.Handler {
	r := chi.NewRouter()
	r.Use(middleware.RequestID)
	r.Use(middleware.Recoverer)
	r.Use(cors(allowedOrigins))
	r.Use(bearerAuth(token))
	r.NotFound(func(w http.ResponseWriter, r *http.Request) {
		writeProblem(w, http.StatusNotFound, "no such endpoint")
	})
	r.MethodNotAllowed(func(w http.ResponseWriter, r *http.Request) {
		writeProblem(w, http.StatusMethodNotAllowed, "method not allowed")
	})
	r.Use(recheck(d.Recheck))
	NewAPI(r, d)
	return r
}

type HealthOutput struct {
	Body struct {
		Version       string `json:"version" doc:"Server build version"`
		Source        string `json:"source" enum:"mock,live" doc:"The one data source this server serves"`
		SchemaVersion int64  `json:"schemaVersion" doc:"Database migration version"`
	}
}

type DailyCaptureOutput struct {
	Body app.DailyCaptureStatus
}

type WorkspaceBody struct {
	SchemaVersion int            `json:"schemaVersion" minimum:"1" doc:"Layout format version, owned by the frontend"`
	Layout        map[string]any `json:"layout" doc:"Dock layout as the frontend serialised it"`
}

type WorkspaceOutput struct {
	Body struct {
		ID string `json:"id"`
		WorkspaceBody
		UpdatedAt time.Time `json:"updatedAt"`
	}
}

type workspaceID struct {
	ID string `path:"id" pattern:"^[a-z0-9-]{1,64}$" doc:"Workspace name, e.g. default"`
}

// Huma does not read path params from embedded structs, so the field is repeated.
type putWorkspaceInput struct {
	ID   string `path:"id" pattern:"^[a-z0-9-]{1,64}$" doc:"Workspace name, e.g. default"`
	Body WorkspaceBody
}

func register(api huma.API, d Deps) {
	huma.Register(api, huma.Operation{
		OperationID: "getHealth", Method: http.MethodGet, Path: "/api/v1/health",
		Summary: "Server version, data source and schema version", Tags: []string{"system"},
	}, func(ctx context.Context, _ *struct{}) (*HealthOutput, error) {
		out := &HealthOutput{}
		out.Body.Version, out.Body.Source, out.Body.SchemaVersion = d.Version, d.Source, d.SchemaVersion
		return out, nil
	})

	huma.Register(api, huma.Operation{
		OperationID: "getDailyCapture", Method: http.MethodGet, Path: "/api/v1/jobs/daily-capture",
		Summary: "Whether the server records the account by itself each day, and how the last run went", Tags: []string{"system"},
	}, func(ctx context.Context, _ *struct{}) (*DailyCaptureOutput, error) {
		out := &DailyCaptureOutput{}
		if d.DailyCapture != nil {
			out.Body = d.DailyCapture()
		}
		return out, nil
	})

	huma.Register(api, huma.Operation{
		OperationID: "getWorkspace", Method: http.MethodGet, Path: "/api/v1/workspaces/{id}",
		Summary: "Load a saved dock layout", Tags: []string{"workspace"},
	}, func(ctx context.Context, in *workspaceID) (*WorkspaceOutput, error) {
		w, err := d.Workspaces.Get(ctx, in.ID)
		if err != nil {
			return nil, problem(ctx, err)
		}
		return workspaceOutput(ctx, w)
	})

	huma.Register(api, huma.Operation{
		OperationID: "putWorkspace", Method: http.MethodPut, Path: "/api/v1/workspaces/{id}",
		Summary: "Save a dock layout", Tags: []string{"workspace"},
	}, func(ctx context.Context, in *putWorkspaceInput) (*WorkspaceOutput, error) {
		layout, err := json.Marshal(in.Body.Layout)
		if err != nil {
			return nil, huma.Error422UnprocessableEntity("layout is not JSON")
		}
		w, err := d.Workspaces.Put(ctx, in.ID, in.Body.SchemaVersion, layout)
		if err != nil {
			return nil, problem(ctx, err)
		}
		return workspaceOutput(ctx, w)
	})
}

func workspaceOutput(ctx context.Context, w workspace.Workspace) (*WorkspaceOutput, error) {
	out := &WorkspaceOutput{}
	out.Body.ID, out.Body.SchemaVersion, out.Body.UpdatedAt = w.ID, w.SchemaVersion, w.UpdatedAt
	if err := json.Unmarshal(w.Layout, &out.Body.Layout); err != nil {
		return nil, problem(ctx, err)
	}
	return out, nil
}
