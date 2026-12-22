package toss

import (
	"context"
	"testing"
	"time"

	"github.com/1ncarnati0n/PBai_backEnd/internal/domain"
)

const (
	minute   = "/api/v1/candles?adjusted=true&before=2026-12-21T15%3A40%3A00%2B09%3A00&count=1&interval=1m&symbol="
	calendar = "/api/v1/market-calendar/KR?date=2026-12-22"
)

func price(code, at, last, currency string) string {
	return `{"symbol":"` + code + `","timestamp":` + at + `,"lastPrice":"` + last + `","currency":"` + currency + `"}`
}

func TestKoreanQuotesUseTheRegularClose(t *testing.T) {
	f, p := start(t)
	p.closeGap = 0
	const at = `"2026-12-22T19:59:59.000+09:00"`
	f.replies["/api/v1/prices?symbols=005930%2C273940%2C000001%2CAAPL"] = reply{200, `{"result":[` + price("005930", at, "177600", "KRW") + "," +
		price("273940", at, "9000", "KRW") + "," + price("000001", "null", "10", "KRW") + "," + price("AAPL", at, "1", "USD") + `]}`}
	f.replies[calendar] = reply{200, `{"result":{"previousBusinessDay":{"date":"2026-12-21","integrated":{"regularMarket":{"endTime":"2026-12-21T15:30:00.000+09:00"}}}}}`}
	f.replies[minute+"005930"] = pageJSON("null", candleJSON("2026-12-21T15:40:00.000+09:00", "185600", "KRW"))
	f.replies[minute+"273940"] = pageJSON("null", "") // listed today
	codes := []string{"005930", "273940", "000001", "AAPL"}
	for range 2 {
		got, err := p.Quotes(context.Background(), domain.MarketKR, codes)
		if err != nil || len(got) != 3 {
			t.Fatalf("%+v, %v", got, err)
		}
		if got[0].PrevClose == nil || got[0].PrevClose.String() != "185600" || got[0].Last.String() != "177600" {
			t.Errorf("%+v", got[0])
		}
		if got[1].PrevClose != nil || got[2].PrevClose != nil || got[2].TradedAt != nil {
			t.Errorf("an unknown close must stay unknown: %+v", got[1:])
		}
	}
	for _, url := range []string{calendar, minute + "005930", minute + "273940"} {
		if f.calls[url] != 1 {
			t.Errorf("%s asked %d times, want once a day", url, f.calls[url])
		}
	}
}

func TestQuotesSurviveAMissingClose(t *testing.T) {
	f, p := start(t)
	p.closeGap = 0
	f.replies["/api/v1/prices?symbols=SPY"] = reply{200, `{"result":[` + price("SPY", `"2026-12-22T23:17:44.000+09:00"`, "728.66", "USD") + `]}`}
	const daily = "/api/v1/candles?adjusted=true&before=2026-12-22T00%3A00%3A00-05%3A00&count=5&interval=1d&symbol=SPY"
	f.replies[daily] = reply{500, `{}`}
	read := func() domain.Quote {
		t.Helper()
		got, err := p.Quotes(context.Background(), domain.MarketUS, []string{"SPY"})
		if err != nil || len(got) != 1 {
			t.Fatalf("%+v, %v", got, err)
		}
		return got[0]
	}
	if q := read(); q.PrevClose != nil || q.Last.String() != "728.66" {
		t.Errorf("%+v", q)
	}
	f.replies[daily] = pageJSON("null", candleJSON("2026-12-22T14:00:00.000+09:00", "728.66", "USD")+","+candleJSON("2026-12-21T14:00:00.000+09:00", "731.48", "USD"))
	if q := read(); q.PrevClose == nil || q.PrevClose.String() != "731.48" {
		t.Errorf("a failed lookup must be tried again, and today's candle skipped: %+v", q)
	}
}

func TestTradingDay(t *testing.T) {
	for _, c := range []struct {
		m        domain.Market
		at, want string
	}{
		{domain.MarketKR, "2026-12-22T08:00:01+09:00", "2026-12-22"},
		{domain.MarketUS, "2026-12-22T10:00:00+09:00", "2026-12-22"}, // 20:00 in New York on the 21st
		{domain.MarketUS, "2026-12-22T09:49:59+09:00", "2026-12-21"}, // still the after-market
		{domain.MarketUS, "2026-07-06T09:00:00+09:00", "2026-07-06"}, // summer time
		{domain.MarketUS, "2026-12-23T05:00:00+09:00", "2026-12-22"},
	} {
		at, _ := time.Parse(time.RFC3339, c.at)
		zone, _ := c.m.Zone()
		if got := tradingDay(c.m, at, zone); got != c.want {
			t.Errorf("%s %s = %s, want %s", c.m, c.at, got, c.want)
		}
	}
}
