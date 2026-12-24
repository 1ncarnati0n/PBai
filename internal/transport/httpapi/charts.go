package httpapi

import (
	"context"
	"net/http"

	"github.com/danielgtaylor/huma/v2"

	"github.com/1ncarnati0n/PBai_backEnd/internal/app"
	"github.com/1ncarnati0n/PBai_backEnd/internal/domain"
)

type ChartOutput struct {
	Body app.ChartView
}

// Huma reads only exported embedded structs, hence the exported inputs.
type SymbolInput struct {
	Market string `path:"market" enum:"KR,US"`
	Code   string `path:"code" pattern:"^[A-Za-z0-9.-]{1,16}$" doc:"Security code; upper-cased"`
}

type BarSetInput struct {
	ID string `path:"id" maxLength:"64" doc:"Bar set id"`
}

type ChartQuery struct {
	Interval   string   `query:"interval" enum:"day,week,month" default:"day" doc:"Bars to build from the stored daily ones"`
	Indicators []string `query:"indicator,explode" maxItems:"16" doc:"Repeat for each one: an id from the indicator list and its parameters, such as bb:20:2"`
}

func (o ChartQuery) app() app.ChartOptions {
	return app.ChartOptions{Interval: domain.Interval(o.Interval), Indicators: o.Indicators}
}

type symbolChartInput struct {
	SymbolInput
	ChartQuery
}

type barSetChartInput struct {
	BarSetInput
	ChartQuery
}

type IndicatorsOutput struct {
	Body struct {
		Version    string                    `json:"version" doc:"Changes when a formula changes any result"`
		Max        int                       `json:"max" doc:"How many one chart may ask for"`
		Indicators []app.IndicatorDefinition `json:"indicators"`
	}
}

type compareInput struct {
	Securities []string `query:"security,explode" required:"true" minItems:"1" maxItems:"5" doc:"Repeat for each one: market and code, such as KR:005930"`
	From       string   `query:"from" format:"date" doc:"Compare from this date on; the first shared one when empty"`
	To         string   `query:"to" format:"date" doc:"Compare up to this date; the last shared one when empty"`
}

type RecentOutput struct {
	Body app.RecentView
}

type CompareOutput struct {
	Body app.CompareView
}

func registerCharts(api huma.API, d Deps) {
	view := func(ctx context.Context, v app.ChartView, err error) (*ChartOutput, error) {
		if err != nil {
			return nil, problem(ctx, err)
		}
		return &ChartOutput{Body: v}, nil
	}

	huma.Register(api, huma.Operation{
		OperationID: "captureBars", Method: http.MethodPost, Path: "/api/v1/charts/{market}/{code}/bar-sets",
		Summary: "Download daily bars from the provider and store them as a new set", Tags: []string{"chart"},
		DefaultStatus: http.StatusCreated,
	}, func(ctx context.Context, in *symbolChartInput) (*ChartOutput, error) {
		v, err := d.Charts.Capture(ctx, domain.Market(in.Market), in.Code, in.app())
		return view(ctx, v, err)
	})

	huma.Register(api, huma.Operation{
		OperationID: "getLatestChart", Method: http.MethodGet, Path: "/api/v1/charts/{market}/{code}/latest",
		Summary: "Chart from the newest stored bar set; 404 until one is captured", Tags: []string{"chart"},
	}, func(ctx context.Context, in *symbolChartInput) (*ChartOutput, error) {
		v, err := d.Charts.Latest(ctx, domain.Market(in.Market), in.Code, in.app())
		return view(ctx, v, err)
	})

	huma.Register(api, huma.Operation{
		OperationID: "getBarSetChart", Method: http.MethodGet, Path: "/api/v1/bar-sets/{id}/chart",
		Summary: "Chart from one stored bar set", Tags: []string{"chart"},
	}, func(ctx context.Context, in *barSetChartInput) (*ChartOutput, error) {
		v, err := d.Charts.BarSet(ctx, in.ID, in.app())
		return view(ctx, v, err)
	})

	huma.Register(api, huma.Operation{
		OperationID: "listIndicators", Method: http.MethodGet, Path: "/api/v1/indicators",
		Summary: "Every indicator a chart can ask for, with its parameters and lines", Tags: []string{"chart"},
	}, func(ctx context.Context, _ *struct{}) (*IndicatorsOutput, error) {
		out := &IndicatorsOutput{}
		out.Body.Version, out.Body.Max, out.Body.Indicators = app.IndicatorVersion, app.MaxIndicators, app.Indicators()
		return out, nil
	})

	huma.Register(api, huma.Operation{
		OperationID: "readRecentCloses", Method: http.MethodPost, Path: "/api/v1/charts/{market}/{code}/recent",
		Summary: "About three months of finished daily closes, read from the provider at most once an hour and not stored", Tags: []string{"chart"},
	}, func(ctx context.Context, in *SymbolInput) (*RecentOutput, error) {
		v, err := d.Charts.Recent(ctx, domain.Market(in.Market), in.Code)
		if err != nil {
			return nil, problem(ctx, err)
		}
		return &RecentOutput{Body: v}, nil
	})

	huma.Register(api, huma.Operation{
		OperationID: "compareSecurities", Method: http.MethodGet, Path: "/api/v1/compare",
		Summary: "Returns, drawdowns and volatility of stored daily closes over the days all of them traded; one security measures a span of its own", Tags: []string{"chart"},
	}, func(ctx context.Context, in *compareInput) (*CompareOutput, error) {
		v, err := d.Charts.Compare(ctx, in.Securities, in.From, in.To)
		if err != nil {
			return nil, problem(ctx, err)
		}
		return &CompareOutput{Body: v}, nil
	})

	// Huma does not mark []*T items nullable, and warm-up values are null.
	for _, name := range []string{"SMALine", "IndicatorLine", "CompareItem"} {
		api.OpenAPI().Components.Schemas.Map()[name].Properties["values"].Items.Nullable = true
	}
}
