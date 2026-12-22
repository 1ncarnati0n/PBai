// Package indicator computes chart indicators. Pure: no I/O, no clock.
package indicator

import "github.com/shopspring/decimal"

// Version identifies the formulas. Raise it when a change alters any result.
const Version = "1"

// SMA is the simple moving average over n values, aligned with the input. The
// first n-1 entries are nil: warm-up, not zero.
func SMA(values []decimal.Decimal, n int) []*decimal.Decimal {
	out := make([]*decimal.Decimal, len(values))
	if n < 1 {
		return out
	}
	sum, div := decimal.Zero, decimal.NewFromInt(int64(n))
	for i, v := range values {
		sum = sum.Add(v)
		if i >= n {
			sum = sum.Sub(values[i-n])
		}
		if i >= n-1 {
			avg := sum.DivRound(div, 4)
			out[i] = &avg
		}
	}
	return out
}
