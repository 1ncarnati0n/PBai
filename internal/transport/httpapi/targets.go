package httpapi

import (
	"context"
	"net/http"

	"github.com/danielgtaylor/huma/v2"
	"github.com/shopspring/decimal"

	"github.com/1ncarnati0n/PBai_backEnd/internal/app"
	"github.com/1ncarnati0n/PBai_backEnd/internal/domain"
)

type TargetsOutput struct {
	Body app.TargetsView
}

type ContributionOutput struct {
	Body app.ContributionView
}

type putTargetsInput struct {
	Account string `path:"account" maxLength:"64" doc:"Account id from listAccounts"`
	Body    struct {
		BaseVersion int64          `json:"baseVersion" minimum:"0" doc:"The version that was edited; 0 for the first save"`
		Confirmed   bool           `json:"confirmed" doc:"The user agreed to targets above the cap on risky assets"`
		Targets     domain.Targets `json:"targets"`
	}
}

type contributionInput struct {
	Account string `path:"account" maxLength:"64" doc:"Account id from listAccounts"`
	Amount  string `query:"amountKrw" required:"true" pattern:"^[0-9]{1,14}$"`
	Source  string `query:"source" enum:"deposit,cash" default:"deposit" doc:"deposit: new money the account does not hold yet; cash: already in the account"`
}

func registerTargets(api huma.API, d Deps) {
	huma.Register(api, huma.Operation{
		OperationID: "getTargets", Method: http.MethodGet, Path: "/api/v1/accounts/{account}/targets",
		Summary: "The account's target weights and how far it is from them", Tags: []string{"targets"},
	}, func(ctx context.Context, in *accountInput) (*TargetsOutput, error) {
		v, err := d.Targets.Get(ctx, in.Account)
		if err != nil {
			return nil, problem(ctx, err)
		}
		return &TargetsOutput{Body: v}, nil
	})

	huma.Register(api, huma.Operation{
		OperationID: "putTargets", Method: http.MethodPut, Path: "/api/v1/accounts/{account}/targets",
		Summary: "Save a new version; earlier versions stay. 409 when another version was saved first, 428 when targets above the risk cap need confirmed, 423 when they add risk while the account is falling", Tags: []string{"targets"},
	}, func(ctx context.Context, in *putTargetsInput) (*TargetsOutput, error) {
		v, err := d.Targets.Save(ctx, in.Account, in.Body.BaseVersion, in.Body.Targets, in.Body.Confirmed)
		if err != nil {
			return nil, problem(ctx, err)
		}
		return &TargetsOutput{Body: v}, nil
	})

	huma.Register(api, huma.Operation{
		OperationID: "getContribution", Method: http.MethodGet, Path: "/api/v1/accounts/{account}/targets/contribution",
		Summary: "How to split money over what is short of its target, without selling; saves and orders nothing", Tags: []string{"targets"},
	}, func(ctx context.Context, in *contributionInput) (*ContributionOutput, error) {
		amount, err := decimal.NewFromString(in.Amount)
		if err != nil {
			return nil, huma.Error422UnprocessableEntity("금액은 숫자여야 합니다")
		}
		v, err := d.Targets.Contribute(ctx, in.Account, amount, in.Source)
		if err != nil {
			return nil, problem(ctx, err)
		}
		return &ContributionOutput{Body: v}, nil
	})
}
