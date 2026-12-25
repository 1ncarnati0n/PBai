package httpapi

import (
	"context"
	"net/http"

	"github.com/danielgtaylor/huma/v2"

	"github.com/1ncarnati0n/PBai_backEnd/internal/app"
	"github.com/1ncarnati0n/PBai_backEnd/internal/domain"
)

type StrategiesOutput struct{ Body app.StrategiesView }

type registerStrategyInput struct{ Body domain.StrategyCard }

type strategyIDInput struct {
	ID string `path:"id"`
}

type StrategyNoteBody struct {
	Note string `json:"note" minLength:"1" maxLength:"1000" doc:"Why"`
}

type dropStrategyInput struct {
	ID   string `path:"id"`
	Body StrategyNoteBody
}

type approveStrategyInput struct {
	ID   string `path:"id"`
	Body app.ApproveInput
}

type revertStrategyInput struct {
	Body struct {
		Current string `json:"current" doc:"The strategy in use as the caller saw it"`
		StrategyNoteBody
	}
}

func registerStrategies(api huma.API, d Deps) {
	const path = "/api/v1/strategies"
	out := func(ctx context.Context, v app.StrategiesView, err error) (*StrategiesOutput, error) {
		if err != nil {
			return nil, problem(ctx, err)
		}
		return &StrategiesOutput{Body: v}, nil
	}
	op := func(id, method, path, summary string) huma.Operation {
		return huma.Operation{OperationID: id, Method: method, Path: path, Summary: summary, Tags: []string{"strategies"}, DefaultStatus: http.StatusOK}
	}
	huma.Register(api, op("listStrategies", http.MethodGet, path, "Every registered strategy, where it stands, and which is in use"),
		func(ctx context.Context, _ *struct{}) (*StrategiesOutput, error) {
			v, err := d.Strategies.List(ctx)
			return out(ctx, v, err)
		})
	huma.Register(api, op("registerStrategy", http.MethodPost, path, "Write a strategy down before it is judged; the principles decide how far it then goes by itself"),
		func(ctx context.Context, in *registerStrategyInput) (*StrategiesOutput, error) {
			v, err := d.Strategies.Register(ctx, in.Body)
			return out(ctx, v, err)
		})
	huma.Register(api, op("testStrategy", http.MethodPost, path+"/{id}/test", "Run the backtest its card describes and hold it to the card's conditions"),
		func(ctx context.Context, in *strategyIDInput) (*StrategiesOutput, error) {
			v, err := d.Strategies.Test(ctx, in.ID)
			return out(ctx, v, err)
		})
	huma.Register(api, op("startStrategyPaper", http.MethodPost, path+"/{id}/paper", "Start following it on real prices, without money"),
		func(ctx context.Context, in *strategyIDInput) (*StrategiesOutput, error) {
			v, err := d.Strategies.StartPaper(ctx, in.ID)
			return out(ctx, v, err)
		})
	huma.Register(api, op("approveStrategy", http.MethodPost, path+"/{id}/approve", "Put it in use for a share of the accounts. 428 says what that means until confirmed. Orders nothing"),
		func(ctx context.Context, in *approveStrategyInput) (*StrategiesOutput, error) {
			v, err := d.Strategies.Approve(ctx, in.ID, in.Body)
			return out(ctx, v, err)
		})
	huma.Register(api, op("dropStrategy", http.MethodPost, path+"/{id}/drop", "Give up on one that is not in use; its record stays"),
		func(ctx context.Context, in *dropStrategyInput) (*StrategiesOutput, error) {
			v, err := d.Strategies.Drop(ctx, in.ID, in.Body.Note)
			return out(ctx, v, err)
		})
	huma.Register(api, op("revertStrategy", http.MethodPost, path+"/revert", "Go back to the strategy in use before this one, or to none"),
		func(ctx context.Context, in *revertStrategyInput) (*StrategiesOutput, error) {
			v, err := d.Strategies.Revert(ctx, in.Body.Current, in.Body.Note)
			return out(ctx, v, err)
		})
}
