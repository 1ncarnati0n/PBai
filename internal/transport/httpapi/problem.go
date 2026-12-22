package httpapi

import (
	"context"
	"errors"
	"log/slog"

	"github.com/danielgtaylor/huma/v2"
	"github.com/go-chi/chi/v5/middleware"

	"github.com/1ncarnati0n/PBai_backEnd/internal/app"
	"github.com/1ncarnati0n/PBai_backEnd/internal/workspace"
)

// problem maps a service error to its HTTP status, the only place that does
// (ARCHITECTURE §9-6). An unexpected error's text goes to the log, not the client.
func problem(ctx context.Context, err error) error {
	switch {
	case errors.Is(err, app.ErrNotFound), errors.Is(err, workspace.ErrNotFound):
		return huma.Error404NotFound(err.Error())
	case errors.Is(err, app.ErrInvalid), errors.Is(err, workspace.ErrInvalid):
		return huma.Error422UnprocessableEntity(err.Error())
	case errors.Is(err, app.ErrUnavailable):
		return huma.Error503ServiceUnavailable(err.Error())
	}
	id := middleware.GetReqID(ctx)
	slog.ErrorContext(ctx, "request failed", "request", id, "err", err)
	return huma.Error500InternalServerError("서버 내부 오류입니다. 요청 ID: " + id)
}
