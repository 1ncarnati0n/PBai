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
	s, _ := p.Read(ctx, ref)
	if _, st := s.CashFor(domain.USD); st != domain.CashMissing {
		t.Error("failed USD lookup must read as missing")
	}

	p = New()
	p.CashAmount = map[domain.Currency]decimal.Decimal{domain.KRW: decimal.Zero}
	s, _ = p.Read(ctx, ref)
	if v, st := s.CashFor(domain.KRW); st != domain.CashKnown || !v.IsZero() {
		t.Error("real zero KRW must be a known 0")
	}

	p = New()
	p.FxFails = true
	s, _ = p.Read(ctx, ref)
	if rate, src := s.Fx(); src != domain.FxConfigFallback || !rate.Equal(d("1400")) {
		t.Errorf("fx = %s %s, want fallback 1400", rate, src)
	}
}

func TestFxItemRejectsWrongPairsAndRanges(t *testing.T) {
	fb := d("1400")
	for _, q := range []marketdata.Quote{
		{Base: "KRW", Quote: "USD", Rate: d("1400")}, // wrong pair
		{Base: "USD", Quote: "JPY", Rate: d("150")},
		{Base: "USD", Quote: "KRW", Rate: d("0.0007")}, // inverted
		{Base: "USD", Quote: "KRW", Rate: d("5000.01")},
	} {
		if i := marketdata.FxItem(q, nil, fb); i.Status != domain.ItemFailed {
			t.Errorf("%+v accepted", q)
		}
	}
	if i := marketdata.FxItem(marketdata.Quote{Base: "usd", Quote: "krw", Rate: d("1415.5")}, nil, fb); i.Status != domain.ItemOK {
		t.Error("valid quote rejected")
	}
	if i := marketdata.FxItem(marketdata.Quote{Base: "USD", Quote: "KRW", Rate: d("1400")}, errors.New("x"), fb); i.Status != domain.ItemFailed {
		t.Error("error must fall back")
	}
}
