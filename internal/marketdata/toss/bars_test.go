package toss

import (
	"context"
	"errors"
	"fmt"
	"testing"

	"github.com/1ncarnati0n/PBai_backEnd/internal/domain"
	"github.com/1ncarnati0n/PBai_backEnd/internal/marketdata"
)

const candlesURL = "/api/v1/candles?adjusted=true&count=200&interval=1d&symbol="

func candleJSON(at, closing, currency string) string {
	return fmt.Sprintf(`{"timestamp":"%s","openPrice":"100","highPrice":"200","lowPrice":"50","closePrice":"%s","volume":"0","currency":"%s"}`, at, closing, currency)
}

func pageJSON(next string, candles string) reply {
	if next != "null" {
		next = `"` + next + `"`
	}
	return reply{200, `{"result":{"candles":[` + candles + `],"nextBefore":` + next + `}}`}
}

func TestDailyBarsPagesAndUsesLocalDates(t *testing.T) {
	f, p := start(t)
	const next = "2026-03-06T14:00:00.000+09:00"
	// US clocks changed on 2026-03-08: midnight is 13:00 in Seoul after it, 14:00 before.
	f.replies[candlesURL+"BRK.B"] = pageJSON(next, candleJSON("2026-03-09T13:00:00.000+09:00", "101.5", "USD"))
	f.replies["/api/v1/candles?adjusted=true&before=2026-03-06T14%3A00%3A00.000%2B09%3A00&count=200&interval=1d&symbol=BRK.B"] =
		pageJSON("null", candleJSON(next, "99", "USD"))
	s, err := p.DailyBars(context.Background(), domain.MarketUS, "BRK.B")
	if err != nil {
		t.Fatal(err)
	}
	if s.Provider != "toss" || !s.Adjusted || len(s.Bars) != 2 || s.Bars[0].Date != "2026-03-06" || s.Bars[1].Date != "2026-03-09" || s.Bars[1].Close.String() != "101.5" {
		t.Errorf("bars = %+v", s)
	}
}

func TestDailyBarsStopsAtThePageLimit(t *testing.T) {
	f, p := start(t)
	at := func(i int) string { return fmt.Sprintf("2026-01-%02dT00:00:00.000+09:00", 20-i) }
	f.replies[candlesURL+"005930"] = pageJSON(at(1), candleJSON(at(0), "100", "KRW"))
	for i := 1; i < 10; i++ {
		f.replies[fmt.Sprintf("/api/v1/candles?adjusted=true&before=2026-01-%02dT00%%3A00%%3A00.000%%2B09%%3A00&count=200&interval=1d&symbol=005930", 20-i)] =
			pageJSON(at(i+1), candleJSON(at(i), "100", "KRW"))
	}
	s, err := p.DailyBars(context.Background(), domain.MarketKR, "005930")
	if err != nil || len(s.Bars) != maxPages {
		t.Errorf("%d bars, %v", len(s.Bars), err)
	}
}

func TestDailyBarsRejects(t *testing.T) {
	const day = "2026-03-25T00:00:00.000+09:00"
	for name, c := range map[string]struct {
		reply reply
		want  error
	}{
		"unknown symbol":   {reply{404, `{"error":{"code":"stock-not-found"}}`}, marketdata.ErrUnknownSymbol},
		"other market":     {pageJSON("null", candleJSON(day, "100", "USD")), marketdata.ErrUnknownSymbol},
		"not midnight":     {pageJSON("null", candleJSON("2026-03-25T09:00:00+09:00", "100", "KRW")), marketdata.ErrUpstream},
		"impossible close": {pageJSON("null", candleJSON(day, "201", "KRW")), marketdata.ErrUpstream},
		"repeated day":     {pageJSON("null", candleJSON(day, "100", "KRW")+","+candleJSON(day, "100", "KRW")), marketdata.ErrUpstream},
		"no bars":          {pageJSON("null", ""), marketdata.ErrUpstream},
		"missing price":    {pageJSON("null", `{"timestamp":"`+day+`","currency":"KRW"}`), marketdata.ErrUpstream},
	} {
		f, p := start(t)
		f.replies[candlesURL+"005930"] = c.reply
		if _, err := p.DailyBars(context.Background(), domain.MarketKR, "005930"); !errors.Is(err, c.want) {
			t.Errorf("%s: %v", name, err)
		}
	}
}
