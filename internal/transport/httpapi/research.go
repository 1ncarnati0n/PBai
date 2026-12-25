package httpapi

import (
	"context"
	"net/http"

	"github.com/danielgtaylor/huma/v2"

	"github.com/1ncarnati0n/PBai_backEnd/internal/app"
)

type ResearchOutput struct{ Body app.ResearchView }

type addPaperInput struct {
	Body struct {
		Ref  string `json:"ref" minLength:"1" maxLength:"300" doc:"DOI, arXiv number or ISBN, bare or in a link"`
		Note string `json:"note" maxLength:"2000" doc:"What the user took from it; goes to the agent. May be empty"`
	}
}

func registerResearch(api huma.API, d Deps) {
	const path = "/api/v1/research"
	out := func(ctx context.Context, v app.ResearchView, err error) (*ResearchOutput, error) {
		if err != nil {
			return nil, problem(ctx, err)
		}
		return &ResearchOutput{Body: v}, nil
	}
	op := func(id, method, path, summary string) huma.Operation {
		return huma.Operation{OperationID: id, Method: method, Path: path, Summary: summary, Tags: []string{"research"}, DefaultStatus: http.StatusOK}
	}
	huma.Register(api, op("getResearch", http.MethodGet, path, "Papers gathered, and candidates for strategies drawn from them"),
		func(ctx context.Context, _ *struct{}) (*ResearchOutput, error) {
			v, err := d.Research.Get(ctx)
			return out(ctx, v, err)
		})
	huma.Register(api, op("refreshResearch", http.MethodPost, path+"/refresh", "Look for new papers now. Free; the server also does it weekly"),
		func(ctx context.Context, _ *struct{}) (*ResearchOutput, error) {
			v, err := d.Research.Refresh(ctx)
			return out(ctx, v, err)
		})
	huma.Register(api, op("addPaper", http.MethodPost, path+"/papers", "Add a source of the user's, once an index confirms it exists; or a new note on one"),
		func(ctx context.Context, in *addPaperInput) (*ResearchOutput, error) {
			v, err := d.Research.Add(ctx, in.Body.Ref, in.Body.Note)
			return out(ctx, v, err)
		})
	huma.Register(api, op("findCandidates", http.MethodPost, path+"/candidates", "Have the agent read what is new and propose. Returns at once with the agent's run; may cost money. Registers nothing"),
		func(ctx context.Context, _ *struct{}) (*AgentRunOutput, error) {
			v, err := d.Agent.Propose(ctx)
			if err != nil {
				return nil, problem(ctx, err)
			}
			return &AgentRunOutput{Body: v}, nil
		})
}
