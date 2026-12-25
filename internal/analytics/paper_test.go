package analytics

import (
	"math"
	"testing"
)

// The research table: an information ratio of 0.5 a year takes about 25 years,
// 0.3 about 69. YearsToTell halves the edge, so twice as much is put in.
func TestYearsToTell(t *testing.T) {
	for ir, years := range map[float64]float64{0.5: 24.7, 0.3: 68.7} {
		e := Edge{Months: 240, Ratio: 2 * ir / math.Sqrt(12)}
		if y := e.YearsToTell(); math.Abs(y-years) > 0.1 {
			t.Errorf("%v: %.1f years, want %v", ir, y, years)
		}
	}
	if y := (Edge{Ratio: -0.1}).YearsToTell(); y != 0 {
		t.Errorf("no edge takes %v", y)
	}
}
