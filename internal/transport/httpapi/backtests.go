package httpapi

import (
	"context"
	"net/http"

	"github.com/danielgtaylor/huma/v2"

	"github.com/1ncarnati0n/PBai_backEnd/internal/app"
	"github.com/1ncarnati0n/PBai_backEnd/internal/domain"
)

type BacktestDataOutput struct{ Body app.BacktestDataView }
type BacktestsOutput struct{ Body app.BacktestsView }
type BacktestOutput struct{ Body app.BacktestView }

type backtestInput struct{ Body domain.BacktestSpec }

type backtestIDInput struct {
	ID string `path:"id"`
}

func registerBacktests(api huma.API, d Deps) {
	huma.Register(api, huma.Operation{
		OperationID: "getBacktestData", Method: http.MethodGet, Path: "/api/v1/backtest-data",
		Summary: "What can be tested, from when, and the defaults", Tags: []string{"backtests"},
	}, func(ctx context.Context, _ *struct{}) (*BacktestDataOutput, error) {
		v, err := d.Backtests.Data(ctx)
		if err != nil {
			return nil, problem(ctx, err)
		}
		return &BacktestDataOutput{Body: v}, nil
	})

	huma.Register(api, huma.Operation{
		OperationID: "refreshBacktestData", Method: http.MethodPost, Path: "/api/v1/backtest-data/refresh",
		Summary: "Download the long history again and keep what changed", Tags: []string{"backtests"}, DefaultStatus: http.StatusOK,
	}, func(ctx context.Context, _ *struct{}) (*BacktestDataOutput, error) {
		v, err := d.Backtests.Refresh(ctx)
		if err != nil {
			return nil, problem(ctx, err)
		}
		return &BacktestDataOutput{Body: v}, nil
	})

	huma.Register(api, huma.Operation{
		OperationID: "listBacktests", Method: http.MethodGet, Path: "/api/v1/backtests",
		Summary: "Every backtest run, newest first", Tags: []string{"backtests"},
	}, func(ctx context.Context, _ *struct{}) (*BacktestsOutput, error) {
		v, err := d.Backtests.List(ctx)
		if err != nil {
			return nil, problem(ctx, err)
		}
		return &BacktestsOutput{Body: v}, nil
	})

	huma.Register(api, huma.Operation{
		OperationID: "runBacktest", Method: http.MethodPost, Path: "/api/v1/backtests",
		Summary: "Test a strategy on past data; every attempt is kept", Tags: []string{"backtests"}, DefaultStatus: http.StatusCreated,
	}, func(ctx context.Context, in *backtestInput) (*BacktestOutput, error) {
		v, err := d.Backtests.Run(ctx, in.Body)
		if err != nil {
			return nil, problem(ctx, err)
		}
		return &BacktestOutput{Body: v}, nil
	})

	huma.Register(api, huma.Operation{
		OperationID: "getBacktest", Method: http.MethodGet, Path: "/api/v1/backtests/{id}",
		Summary: "One backtest as it came out, its confidence judged by the attempts made since", Tags: []string{"backtests"},
	}, func(ctx context.Context, in *backtestIDInput) (*BacktestOutput, error) {
		v, err := d.Backtests.Get(ctx, in.ID)
		if err != nil {
			return nil, problem(ctx, err)
		}
		return &BacktestOutput{Body: v}, nil
	})
}
