package mock

import (
	"context"
	"errors"
	"testing"

	"github.com/shopspring/decimal"

	"github.com/1ncarnati0n/PBai_backEnd/internal/domain"
	"github.com/1ncarnati0n/PBai_backEnd/internal/marketdata"
)

// The three failure scenarios that guard the data-quality rules.
func TestScenarios(t *testing.T) {
	ctx := context.Background()

	p := New()
	p.CashFails = map[domain.Currency]bool{domain.USD: true}
	s, _ := p.Snapshot(ctx)
	if _, st := s.CashFor(domain.USD); st != domain.CashMissing {
		t.Error("failed USD lookup must read as missing")
	}

	p = New()
	p.CashAmount = map[domain.Currency]decimal.Decimal{domain.KRW: decimal.Zero}
	s, _ = p.Snapshot(ctx)
	if v, st := s.CashFor(domain.KRW); st != domain.CashKnown || !v.IsZero() {
		t.Error("real zero KRW must be a known 0")
	}

	p = New()
	p.FxFails = true
	s, _ = p.Snapshot(ctx)
	if s.FxSource != domain.FxConfigFallback || !s.FxUSDKRW.Equal(d("1400")) {
		t.Errorf("fx = %s %s, want fallback 1400", s.FxUSDKRW, s.FxSource)
	}
}

func TestFxFromQuoteRejectsWrongPairsAndRanges(t *testing.T) {
	fb := d("1400")
	for _, q := range []marketdata.Quote{
		{Base: "KRW", Quote: "USD", Rate: d("1400")}, // wrong pair
		{Base: "USD", Quote: "JPY", Rate: d("150")},
		{Base: "USD", Quote: "KRW", Rate: d("0.0007")}, // inverted
		{Base: "USD", Quote: "KRW", Rate: d("5000.01")},
	} {
		if _, src := marketdata.FxFromQuote(q, nil, fb); src != domain.FxConfigFallback {
			t.Errorf("%+v accepted", q)
		}
	}
	if _, src := marketdata.FxFromQuote(marketdata.Quote{Base: "usd", Quote: "krw", Rate: d("1415.5")}, nil, fb); src != domain.FxFetched {
		t.Error("valid quote rejected")
	}
	if _, src := marketdata.FxFromQuote(marketdata.Quote{Base: "USD", Quote: "KRW", Rate: d("1400")}, errors.New("x"), fb); src != domain.FxConfigFallback {
		t.Error("error must fall back")
	}
}
