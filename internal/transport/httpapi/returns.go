package httpapi

import (
	"context"
	"net/http"

	"github.com/danielgtaylor/huma/v2"

	"github.com/1ncarnati0n/PBai_backEnd/internal/app"
)

type ReturnsOutput struct {
	Body app.ReturnsView
}

type RestOutput struct {
	Body app.RestView
}

type returnsInput struct {
	Account   string `path:"account" maxLength:"64" doc:"Account id from listAccounts"`
	Benchmark string `query:"benchmark" pattern:"^([A-Za-z0-9]{1,16})?$" doc:"Code of a Korean-listed security to compare with; empty for none"`
}

func registerReturns(api huma.API, d Deps) {
	huma.Register(api, huma.Operation{
		OperationID: "getReturns", Method: http.MethodGet, Path: "/api/v1/accounts/{account}/returns",
		Summary: "Money-weighted return since the first deposit, and the same money in one fund", Tags: []string{"portfolio"},
	}, func(ctx context.Context, in *returnsInput) (*ReturnsOutput, error) {
		v, err := d.Returns.Since(ctx, in.Account, in.Benchmark)
		if err != nil {
			return nil, problem(ctx, err)
		}
		return &ReturnsOutput{Body: v}, nil
	})

	huma.Register(api, huma.Operation{
		OperationID: "getSnapshotChangeRest", Method: http.MethodGet, Path: "/api/v1/snapshots/{id}/change/rest",
		Summary: "The rest of a change, split into money put in, income and costs from the provider's record", Tags: []string{"portfolio"},
	}, func(ctx context.Context, in *changeInput) (*RestOutput, error) {
		v, err := d.Returns.Rest(ctx, in.ID, in.From)
		if err != nil {
			return nil, problem(ctx, err)
		}
		return &RestOutput{Body: v}, nil
	})
}
