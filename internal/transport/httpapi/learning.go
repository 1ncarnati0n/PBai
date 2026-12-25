package httpapi

import (
	"context"
	"net/http"

	"github.com/danielgtaylor/huma/v2"

	"github.com/1ncarnati0n/PBai_backEnd/internal/app"
)

type LearningOutput struct{ Body app.LearningView }

type LessonOutput struct{ Body app.LessonView }

type lessonInput struct {
	ID        string `path:"id"`
	AccountID string `query:"accountId" doc:"Whose figures the question may use; empty for made-up ones"`
}

type answerLessonInput struct {
	ID        string `path:"id"`
	AccountID string `query:"accountId" doc:"Whose figures the next question may use"`
	Body      struct {
		Key    string `json:"key" maxLength:"60" doc:"From the question"`
		Choice int    `json:"choice" minimum:"0" doc:"Index into the question's choices"`
	}
}

func registerLearning(api huma.API, d Deps) {
	const path = "/api/v1/learning"
	out := func(ctx context.Context, v app.LessonView, err error) (*LessonOutput, error) {
		if err != nil {
			return nil, problem(ctx, err)
		}
		return &LessonOutput{Body: v}, nil
	}
	op := func(id, method, path, summary string) huma.Operation {
		return huma.Operation{OperationID: id, Method: method, Path: path, Summary: summary, Tags: []string{"learning"}, DefaultStatus: http.StatusOK}
	}
	huma.Register(api, op("listLessons", http.MethodGet, path, "Every lesson and how well it is known"),
		func(ctx context.Context, _ *struct{}) (*LearningOutput, error) {
			v, err := d.Learning.List(ctx)
			if err != nil {
				return nil, problem(ctx, err)
			}
			return &LearningOutput{Body: v}, nil
		})
	huma.Register(api, op("getLesson", http.MethodGet, path+"/{id}", "A lesson's question, on the account's own figures where they fit. Records nothing"),
		func(ctx context.Context, in *lessonInput) (*LessonOutput, error) {
			v, err := d.Learning.Get(ctx, in.AccountID, in.ID)
			return out(ctx, v, err)
		})
	huma.Register(api, op("readLesson", http.MethodPost, path+"/{id}/read", "Open the explanation. Answers on the same day are then practice"),
		func(ctx context.Context, in *lessonInput) (*LessonOutput, error) {
			v, err := d.Learning.Read(ctx, in.AccountID, in.ID)
			return out(ctx, v, err)
		})
	huma.Register(api, op("answerLesson", http.MethodPost, path+"/{id}/answer", "Mark an answer and keep it; the reply also holds the next question"),
		func(ctx context.Context, in *answerLessonInput) (*LessonOutput, error) {
			v, err := d.Learning.Answer(ctx, in.AccountID, in.ID, in.Body.Key, in.Body.Choice)
			return out(ctx, v, err)
		})
}
