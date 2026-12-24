package marketdata

import (
	"context"
	"fmt"
	"time"

	"github.com/1ncarnati0n/PBai_backEnd/internal/domain"
)

// RecentCount is about three months of trading days, and an unfinished one.
const RecentCount = 64

// BarReader downloads adjusted daily bars. The provider fills Provider,
// Adjusted and Bars; the app stamps the rest.
type BarReader interface {
	DailyBars(ctx context.Context, m domain.Market, code string) (domain.BarSet, error)
	// RecentBars is the end of DailyBars in one call: at least RecentCount of them when there are.
	RecentBars(ctx context.Context, m domain.Market, code string) (domain.BarSet, error)
}

// CheckBars rejects a series a chart or indicator could not trust: empty, not
// strictly ascending by date, or with impossible prices. A halted day is
// valid: flat prices and zero volume.
func CheckBars(bars []domain.Bar) error {
	if len(bars) == 0 {
		return fmt.Errorf("%w: no bars", ErrUpstream)
	}
	prev := ""
	for _, b := range bars {
		if _, err := time.Parse(time.DateOnly, b.Date); err != nil || b.Date <= prev {
			return fmt.Errorf("%w: bar date %q after %q", ErrUpstream, b.Date, prev)
		}
		prev = b.Date
		for _, p := range []struct{ low, high bool }{
			{b.Low.LessThanOrEqual(b.Open), b.High.GreaterThanOrEqual(b.Open)},
			{b.Low.LessThanOrEqual(b.Close), b.High.GreaterThanOrEqual(b.Close)},
		} {
			if !p.low || !p.high || !b.Low.IsPositive() || b.Volume.IsNegative() {
				return fmt.Errorf("%w: impossible bar on %s", ErrUpstream, b.Date)
			}
		}
	}
	return nil
}
