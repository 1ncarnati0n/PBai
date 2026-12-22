package indicator

import (
	"testing"

	"github.com/shopspring/decimal"
)

func TestSMA(t *testing.T) {
	in := []decimal.Decimal{}
	for _, v := range []int64{1, 2, 4, 8, 16} {
		in = append(in, decimal.NewFromInt(v))
	}
	want := []string{"", "", "2.3333", "4.6667", "9.3333"} // 7/3, 14/3, 28/3
	for i, v := range SMA(in, 3) {
		if (v == nil) != (want[i] == "") || (v != nil && v.String() != want[i]) {
			t.Errorf("SMA[%d] = %v, want %q", i, v, want[i])
		}
	}
	for _, n := range []int{0, 6} {
		out := SMA(in, n)
		if len(out) != len(in) {
			t.Fatalf("window %d: %d values", n, len(out))
		}
		for _, v := range out {
			if v != nil {
				t.Errorf("window %d: got %v, want only warm-up", n, v)
			}
		}
	}
}
