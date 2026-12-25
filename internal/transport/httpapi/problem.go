package httpapi

import (
	"context"
	"errors"
	"log/slog"
	"math"
	"net/http"
	"strconv"

	"github.com/danielgtaylor/huma/v2"
	"github.com/go-chi/chi/v5/middleware"

	"github.com/1ncarnati0n/PBai_backEnd/internal/app"
	"github.com/1ncarnati0n/PBai_backEnd/internal/domain"
	"github.com/1ncarnati0n/PBai_backEnd/internal/workspace"
)

// problem maps a service error to its HTTP status, the only place that does
// (ARCHITECTURE §9-6). An unexpected error's text goes to the log, not the client.
func problem(ctx context.Context, err error) error {
	switch {
	case errors.Is(err, app.ErrNotFound), errors.Is(err, workspace.ErrNotFound):
		return huma.Error404NotFound(err.Error())
	case errors.Is(err, domain.ErrStaleOrder):
		return huma.Error409Conflict(err.Error())
	case errors.Is(err, app.ErrUnknownSymbol):
		return huma.Error404NotFound(app.ErrUnknownSymbol.Error())
	case errors.Is(err, app.ErrInvalid), errors.Is(err, workspace.ErrInvalid):
		return huma.Error422UnprocessableEntity(err.Error())
	case errors.Is(err, app.ErrConflict):
		return huma.Error409Conflict(err.Error())
	case errors.Is(err, app.ErrNeedsConfirmation):
		return huma.NewError(http.StatusPreconditionRequired, err.Error())
	case errors.Is(err, app.ErrCooling):
		return huma.NewError(http.StatusLocked, err.Error())
	case errors.Is(err, app.ErrUnavailable):
		return huma.Error503ServiceUnavailable(err.Error())
	}
	id := middleware.GetReqID(ctx)
	var limited *app.RateLimitError
	if errors.As(err, &limited) {
		wait := strconv.Itoa(int(math.Ceil(limited.RetryAfter.Seconds())))
		return huma.ErrorWithHeaders(huma.Error503ServiceUnavailable(limited.Error()), http.Header{"Retry-After": {wait}})
	}
	for _, up := range []error{app.ErrUpstreamForbidden, app.ErrUpstreamCredentials, app.ErrUpstream, app.ErrHistory, app.ErrPapers} {
		if errors.Is(err, up) {
			slog.ErrorContext(ctx, "provider failed", "request", id, "err", err)
			return huma.Error502BadGateway(up.Error())
		}
	}
	slog.ErrorContext(ctx, "request failed", "request", id, "err", err)
	return huma.Error500InternalServerError("서버 내부 오류입니다. 요청 ID: " + id)
}
