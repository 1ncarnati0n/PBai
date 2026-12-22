package toss

import (
	"context"
	"testing"

	"github.com/shopspring/decimal"
)

func TestReadFillsLeverage(t *testing.T) {
	f, p := start(t)
	s, err := p.Read(context.Background(), "7")
	if err != nil {
		t.Fatal(err)
	}
	if a, b := s.Holdings[0].Leverage, s.Holdings[1].Leverage; a == nil || a.String() != "2" || b == nil || b.String() != "1" {
		t.Errorf("factors = %v, %v", a, b)
	}

	// The holdings are kept when the factors cannot be read, and stay unknown.
	f.replies["/api/v1/stocks?symbols=0101N0%2CAAPL"] = reply{500, `{}`}
	s, err = p.Read(context.Background(), "7")
	if err != nil || len(s.Holdings) != 2 || s.Holdings[0].Leverage != nil || s.Holdings[1].Leverage != nil {
		t.Errorf("%+v, %v", s.Holdings, err)
	}
}

func TestLeverage(t *testing.T) {
	for _, c := range []struct{ kind, factor, want string }{
		{"STOCK", "", "1"}, {"DEPOSITARY_RECEIPT", "", "1"},
		{"ETF", "1", "1"}, {"ETF", "-3", "-3"}, {"ETN", "-0.5", "-0.5"},
		{"ETF", "", "unknown"}, {"ETF", "89", "unknown"}, {"ETF", "0", "unknown"}, {"STOCK_WARRANTS", "", "unknown"},
	} {
		var factor *decimal.Decimal
		if c.factor != "" {
			factor = new(decimal.RequireFromString(c.factor))
		}
		got := "unknown"
		if v := leverage(c.kind, factor); v != nil {
			got = v.String()
		}
		if got != c.want {
			t.Errorf("%s %q = %s, want %s", c.kind, c.factor, got, c.want)
		}
	}
}
