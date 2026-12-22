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

type symbolInput struct {
	Market string `path:"market" enum:"KR,US"`
	Code   string `path:"code" pattern:"^[A-Za-z0-9.-]{1,16}$" doc:"Security code; upper-cased"`
}

type barSetInput struct {
	ID string `path:"id" maxLength:"64" doc:"Bar set id"`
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
	}, func(ctx context.Context, in *symbolInput) (*ChartOutput, error) {
		v, err := d.Charts.Capture(ctx, domain.Market(in.Market), in.Code)
		return view(ctx, v, err)
	})

	huma.Register(api, huma.Operation{
		OperationID: "getLatestChart", Method: http.MethodGet, Path: "/api/v1/charts/{market}/{code}/latest",
		Summary: "Daily chart from the newest stored bar set; 404 until one is captured", Tags: []string{"chart"},
	}, func(ctx context.Context, in *symbolInput) (*ChartOutput, error) {
		v, err := d.Charts.Latest(ctx, domain.Market(in.Market), in.Code)
		return view(ctx, v, err)
	})

	huma.Register(api, huma.Operation{
		OperationID: "getBarSetChart", Method: http.MethodGet, Path: "/api/v1/bar-sets/{id}/chart",
		Summary: "Daily chart from one stored bar set", Tags: []string{"chart"},
	}, func(ctx context.Context, in *barSetInput) (*ChartOutput, error) {
		v, err := d.Charts.BarSet(ctx, in.ID)
		return view(ctx, v, err)
	})

	// Huma does not mark []*T items nullable, and warm-up values are null.
	api.OpenAPI().Components.Schemas.Map()["SMALine"].Properties["values"].Items.Nullable = true
}
