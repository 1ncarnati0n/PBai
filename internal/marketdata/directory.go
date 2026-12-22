package marketdata

import (
	"context"

	"github.com/1ncarnati0n/PBai_backEnd/internal/domain"
)

// Directory lists every security the provider can chart. It is large and
// changes daily at most, so callers keep it.
type Directory interface {
	Securities(ctx context.Context) ([]domain.Security, error)
}
