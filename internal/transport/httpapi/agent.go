package httpapi

import (
	"context"
	"net/http"

	"github.com/danielgtaylor/huma/v2"
	"github.com/shopspring/decimal"

	"github.com/1ncarnati0n/PBai_backEnd/internal/agent"
)

type AgentStatusOutput struct{ Body agent.StatusView }

type AgentRunsOutput struct{ Body agent.RunsView }

type AgentRunOutput struct{ Body agent.RunView }

type askAgentInput struct{ Body agent.AskInput }

type agentRunInput struct {
	ID string `path:"id"`
}

type agentLimitInput struct {
	Body struct {
		Base     int64           `json:"base" doc:"Version the change was made on; 0 before the first save"`
		LimitUSD decimal.Decimal `json:"limitUsd" pattern:"^[0-9]{1,4}([.][0-9]{1,2})?$" doc:"Dollars for a calendar month"`
	}
}

func registerAgent(api huma.API, d Deps) {
	const path = "/api/v1/agent"
	status := func(ctx context.Context, v agent.StatusView, err error) (*AgentStatusOutput, error) {
		if err != nil {
			return nil, problem(ctx, err)
		}
		return &AgentStatusOutput{Body: v}, nil
	}
	run := func(ctx context.Context, v agent.RunView, err error) (*AgentRunOutput, error) {
		if err != nil {
			return nil, problem(ctx, err)
		}
		return &AgentRunOutput{Body: v}, nil
	}
	op := func(id, method, path, summary string) huma.Operation {
		return huma.Operation{OperationID: id, Method: method, Path: path, Summary: summary, Tags: []string{"agent"}, DefaultStatus: http.StatusOK}
	}
	huma.Register(api, op("getAgent", http.MethodGet, path, "Whether a question can be asked, and what this month has cost"),
		func(ctx context.Context, _ *struct{}) (*AgentStatusOutput, error) {
			v, err := d.Agent.Status(ctx)
			return status(ctx, v, err)
		})
	huma.Register(api, op("setAgentLimit", http.MethodPut, path+"/limit", "Change the monthly limit"),
		func(ctx context.Context, in *agentLimitInput) (*AgentStatusOutput, error) {
			v, err := d.Agent.SetLimit(ctx, in.Body.Base, in.Body.LimitUSD)
			return status(ctx, v, err)
		})
	huma.Register(api, op("listAgentRuns", http.MethodGet, path+"/runs", "The latest questions with their answers"),
		func(ctx context.Context, _ *struct{}) (*AgentRunsOutput, error) {
			v, err := d.Agent.Runs(ctx)
			if err != nil {
				return nil, problem(ctx, err)
			}
			return &AgentRunsOutput{Body: v}, nil
		})
	huma.Register(api, op("askAgent", http.MethodPost, path+"/runs", "Ask a question. Returns at once with the run under way; may cost money. 409 when one is under way or the limit is reached"),
		func(ctx context.Context, in *askAgentInput) (*AgentRunOutput, error) {
			v, err := d.Agent.Ask(ctx, in.Body)
			return run(ctx, v, err)
		})
	huma.Register(api, op("getAgentRun", http.MethodGet, path+"/runs/{id}", "One run, as far as it is"),
		func(ctx context.Context, in *agentRunInput) (*AgentRunOutput, error) {
			v, err := d.Agent.Run(ctx, in.ID)
			return run(ctx, v, err)
		})
	huma.Register(api, op("cancelAgentRun", http.MethodPost, path+"/runs/{id}/cancel", "Stop a run. What was already called is still paid for"),
		func(ctx context.Context, in *agentRunInput) (*AgentRunOutput, error) {
			v, err := d.Agent.Cancel(ctx, in.ID)
			return run(ctx, v, err)
		})
}
