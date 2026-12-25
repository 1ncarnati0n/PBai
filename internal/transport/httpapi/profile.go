package httpapi

import (
	"context"
	"net/http"

	"github.com/danielgtaylor/huma/v2"

	"github.com/1ncarnati0n/PBai_backEnd/internal/app"
	"github.com/1ncarnati0n/PBai_backEnd/internal/domain"
)

type ProfileOutput struct {
	Body app.ProfileView
}

type putProfileInput struct {
	Body struct {
		BaseVersion int64          `json:"baseVersion" minimum:"0" doc:"The version that was edited; 0 for the first save"`
		Profile     domain.Profile `json:"profile"`
	}
}

func registerProfile(api huma.API, d Deps) {
	huma.Register(api, huma.Operation{
		OperationID: "getProfile", Method: http.MethodGet, Path: "/api/v1/profile",
		Summary: "What the user says about themselves; empty before the first save", Tags: []string{"profile"},
	}, func(ctx context.Context, _ *struct{}) (*ProfileOutput, error) {
		v, err := d.Profiles.Get(ctx)
		if err != nil {
			return nil, problem(ctx, err)
		}
		return &ProfileOutput{Body: v}, nil
	})

	huma.Register(api, huma.Operation{
		OperationID: "putProfile", Method: http.MethodPut, Path: "/api/v1/profile",
		Summary: "Save a new version of the profile. 409 when another version was saved first", Tags: []string{"profile"},
	}, func(ctx context.Context, in *putProfileInput) (*ProfileOutput, error) {
		v, err := d.Profiles.Save(ctx, in.Body.BaseVersion, in.Body.Profile)
		if err != nil {
			return nil, problem(ctx, err)
		}
		return &ProfileOutput{Body: v}, nil
	})
}
