package httpapi

import (
	"context"
	"errors"
	"fmt"
	"net/http"
	"strings"
	"testing"
	"time"

	"github.com/danielgtaylor/huma/v2"

	"github.com/1ncarnati0n/PBai_backEnd/internal/app"
)

func TestProviderFailuresHideDetail(t *testing.T) {
	for _, kind := range []error{app.ErrUpstream, app.ErrUpstreamForbidden, app.ErrUpstreamCredentials} {
		err := problem(context.Background(), fmt.Errorf("%w: upstream detail", kind))
		var se huma.StatusError
		if !errors.As(err, &se) || se.GetStatus() != http.StatusBadGateway || strings.Contains(err.Error(), "upstream detail") {
			t.Errorf("%v became %v", kind, err)
		}
	}
	err := problem(context.Background(), &app.RateLimitError{RetryAfter: 1500 * time.Millisecond})
	var se huma.StatusError
	var he huma.HeadersError
	if !errors.As(err, &se) || se.GetStatus() != http.StatusServiceUnavailable || !errors.As(err, &he) || he.GetHeaders().Get("Retry-After") != "2" {
		t.Errorf("rate limit became %v", err)
	}
}
