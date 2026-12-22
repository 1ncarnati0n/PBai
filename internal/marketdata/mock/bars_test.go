package mock

import (
	"context"
	"errors"
	"reflect"
	"testing"
	"time"

	"github.com/1ncarnati0n/PBai_backEnd/internal/domain"
	"github.com/1ncarnati0n/PBai_backEnd/internal/marketdata"
)

func TestDailyBars(t *testing.T) {
	ctx := context.Background()
	p := New()
	p.Now = func() time.Time { return time.Date(2026, 12, 20, 3, 0, 0, 0, time.UTC) } // a Sunday
	s, err := p.DailyBars(ctx, domain.MarketKR, HaltedCode)
	if err != nil {
		t.Fatal(err)
	}
	last := s.Bars[len(s.Bars)-1]
	if len(s.Bars) != barCount || last.Date != "2026-12-18" || last.Close.String() != "198000" {
		t.Errorf("%d bars ending %+v", len(s.Bars), last)
	}
	if h := s.Bars[len(s.Bars)-1-haltedBack]; !h.Volume.IsZero() || !h.High.Equal(h.Low) {
		t.Errorf("halted day = %+v", h)
	}
	volumes := map[string]bool{}
	for _, b := range s.Bars[len(s.Bars)-20:] {
		volumes[b.Volume.String()] = true
	}
	if len(volumes) < 15 {
		t.Errorf("20 days share %d volumes", len(volumes))
	}
	if again, _ := p.DailyBars(ctx, domain.MarketKR, HaltedCode); !reflect.DeepEqual(s, again) {
		t.Error("the series is not repeatable")
	}
	if s, err := p.DailyBars(ctx, domain.MarketKR, ShortCode); err != nil || len(s.Bars) != shortBars {
		t.Errorf("short series: %d bars, %v", len(s.Bars), err)
	}
	if _, err := p.DailyBars(ctx, domain.MarketUS, HaltedCode); !errors.Is(err, marketdata.ErrUnknownSymbol) {
		t.Errorf("wrong market: %v", err)
	}
}
