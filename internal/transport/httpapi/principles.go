package httpapi

import (
	"context"
	"net/http"

	"github.com/danielgtaylor/huma/v2"

	"github.com/1ncarnati0n/PBai_backEnd/internal/app"
	"github.com/1ncarnati0n/PBai_backEnd/internal/domain"
)

type PrinciplesOutput struct {
	Body app.PrinciplesView
}

type AssessmentOutput struct {
	Body app.Assessment
}

type PrinciplesHistoryOutput struct {
	Body struct {
		Revisions []domain.PrinciplesRevision `json:"revisions" doc:"Newest first"`
	}
}

type previewPrinciplesInput struct {
	Body domain.Principles
}

type putPrinciplesInput struct {
	Body struct {
		BaseVersion int64             `json:"baseVersion" minimum:"0" doc:"The version that was edited; 0 for the first save"`
		Confirmed   bool              `json:"confirmed" doc:"The user agreed to raise the risk cap"`
		Principles  domain.Principles `json:"principles"`
	}
}

func registerPrinciples(api huma.API, d Deps) {
	huma.Register(api, huma.Operation{
		OperationID: "getPrinciples", Method: http.MethodGet, Path: "/api/v1/principles",
		Summary: "The user's investment principles, or suggested values when none are saved", Tags: []string{"principles"},
	}, func(ctx context.Context, _ *struct{}) (*PrinciplesOutput, error) {
		v, err := d.Principles.Get(ctx)
		if err != nil {
			return nil, problem(ctx, err)
		}
		return &PrinciplesOutput{Body: v}, nil
	})

	huma.Register(api, huma.Operation{
		OperationID: "putPrinciples", Method: http.MethodPut, Path: "/api/v1/principles",
		Summary: "Save a new version; earlier versions stay. 409 when another version was saved first, 428 when raising the risk cap needs confirmed, 423 when it has to wait while the account is falling", Tags: []string{"principles"},
	}, func(ctx context.Context, in *putPrinciplesInput) (*PrinciplesOutput, error) {
		v, err := d.Principles.Save(ctx, in.Body.BaseVersion, in.Body.Principles, in.Body.Confirmed)
		if err != nil {
			return nil, problem(ctx, err)
		}
		return &PrinciplesOutput{Body: v}, nil
	})

	huma.Register(api, huma.Operation{
		OperationID: "previewPrinciples", Method: http.MethodPost, Path: "/api/v1/principles/preview",
		Summary: "What these principles would mean; saves nothing", Tags: []string{"principles"},
		DefaultStatus: http.StatusOK,
	}, func(ctx context.Context, in *previewPrinciplesInput) (*AssessmentOutput, error) {
		a, err := d.Principles.Assess(ctx, in.Body)
		if err != nil {
			return nil, problem(ctx, err)
		}
		return &AssessmentOutput{Body: a}, nil
	})

	huma.Register(api, huma.Operation{
		OperationID: "listPrinciplesHistory", Method: http.MethodGet, Path: "/api/v1/principles/history",
		Summary: "Every saved version", Tags: []string{"principles"},
	}, func(ctx context.Context, _ *struct{}) (*PrinciplesHistoryOutput, error) {
		list, err := d.Principles.History(ctx)
		if err != nil {
			return nil, problem(ctx, err)
		}
		out := &PrinciplesHistoryOutput{}
		out.Body.Revisions = list
		return out, nil
	})
}
