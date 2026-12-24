package app

import (
	"context"
	"errors"
	"fmt"
	"slices"
	"strings"
	"time"

	"github.com/shopspring/decimal"

	"github.com/1ncarnati0n/PBai_backEnd/internal/analytics"
	"github.com/1ncarnati0n/PBai_backEnd/internal/classify"
	"github.com/1ncarnati0n/PBai_backEnd/internal/domain"
)

// MaxCompared is how many lines still read apart on one chart.
const MaxCompared = 5

// CompareView measures securities over the same days: from the first to the
// last date in the asked range on which every one of them has a finished bar.
type CompareView struct {
	From    string        `json:"from" doc:"First compared date; empty while missing is not"`
	To      string        `json:"to" doc:"Last compared date"`
	Dates   []string      `json:"dates" doc:"Every date from from to to on which any of them traded"`
	Items   []CompareItem `json:"items" doc:"In the requested order"`
	Missing []ComparedKey `json:"missing" doc:"Securities without a stored bar set. When any, nothing is compared: capture them and ask again"`
}

type ComparedKey struct {
	Market domain.Market `json:"market" enum:"KR,US"`
	Code   string        `json:"code"`
}

type CompareItem struct {
	ComparedKey
	BarSetID   string             `json:"barSetId"`
	Currency   domain.Currency    `json:"currency" enum:"KRW,USD" doc:"Returns are in this currency; exchange rates are not applied"`
	Provider   string             `json:"provider"`
	Adjusted   bool               `json:"adjusted"`
	AsOf       time.Time          `json:"asOf" doc:"When the bars were downloaded"`
	FirstDate  string             `json:"firstDate" doc:"First stored date"`
	LastDate   string             `json:"lastDate" doc:"Last stored date with a finished bar"`
	StartClose decimal.Decimal    `json:"startClose"`
	EndClose   decimal.Decimal    `json:"endClose"`
	Values     []*decimal.Decimal `json:"values" doc:"Return since from in percent, one per date; null on a day it did not trade"`
	analytics.Performance
}

// Compare reads the newest stored set of each security, written as KR:005930.
// from and to may be empty. It never calls the provider.
func (c *Charts) Compare(ctx context.Context, securities []string, from, to string) (CompareView, error) {
	view := CompareView{Dates: []string{}, Items: []CompareItem{}, Missing: []ComparedKey{}}
	if len(securities) == 0 || len(securities) > MaxCompared {
		return view, fmt.Errorf("%w: 비교는 한 종목에서 %d종목까지입니다", ErrInvalid, MaxCompared)
	}
	var keys []ComparedKey
	var closes [][]analytics.Close // of the finished bars
	for _, text := range securities {
		market, code, _ := strings.Cut(text, ":")
		if (market != string(domain.MarketKR) && market != string(domain.MarketUS)) || code == "" {
			return view, fmt.Errorf("%w: 종목 %q을(를) 읽을 수 없습니다", ErrInvalid, text)
		}
		k := classify.KeyOf(domain.Market(market), code)
		key := ComparedKey{Market: k.Market, Code: k.Code}
		if slices.Contains(keys, key) {
			return view, fmt.Errorf("%w: %s 종목이 두 번 들어 있습니다", ErrInvalid, text)
		}
		keys = append(keys, key)
		set, err := c.store.LatestBarSet(ctx, k.Market, k.Code)
		if errors.Is(err, ErrNotFound) {
			view.Missing = append(view.Missing, key)
			continue
		}
		if err != nil {
			return view, err
		}
		unfinished, err := set.LastUnfinished()
		if err != nil {
			return view, fmt.Errorf("bar set %s: %w", set.ID, err)
		}
		bars := set.Bars
		if unfinished {
			bars = bars[:len(bars)-1]
		}
		if len(bars) == 0 {
			return view, fmt.Errorf("%w: %s 종목에 끝난 거래일이 없습니다", ErrInvalid, text)
		}
		line := make([]analytics.Close, len(bars))
		for i, b := range bars {
			line[i] = analytics.Close{Date: b.Date, Price: b.Close}
		}
		closes = append(closes, line)
		view.Items = append(view.Items, CompareItem{
			ComparedKey: key, BarSetID: set.ID, Currency: set.Market.Currency(), Provider: set.Provider, Adjusted: set.Adjusted,
			AsOf: set.CapturedAt, FirstDate: line[0].Date, LastDate: line[len(line)-1].Date,
		})
	}
	if len(view.Missing) > 0 {
		view.Items = []CompareItem{}
		return view, nil
	}

	traded := map[string]int{} // how many of them traded that day
	for _, line := range closes {
		for _, d := range line {
			if d.Date >= from && (to == "" || d.Date <= to) {
				traded[d.Date]++
			}
		}
	}
	var shared []string
	for date, n := range traded {
		if n == len(closes) {
			shared = append(shared, date)
		}
	}
	if len(shared) < 2 {
		return view, fmt.Errorf("%w: 이 기간에 모든 종목이 함께 거래한 날이 이틀보다 적습니다", ErrInvalid)
	}
	view.From, view.To = slices.Min(shared), slices.Max(shared)
	for date := range traded {
		if date >= view.From && date <= view.To {
			view.Dates = append(view.Dates, date)
		}
	}
	slices.Sort(view.Dates)

	for i, line := range closes {
		line = slices.DeleteFunc(line, func(d analytics.Close) bool { return d.Date < view.From || d.Date > view.To })
		item := &view.Items[i]
		item.StartClose, item.EndClose = line[0].Price, line[len(line)-1].Price
		item.Performance = analytics.PerformanceOf(line)
		item.Values = make([]*decimal.Decimal, len(view.Dates))
		for _, d := range line {
			at, _ := slices.BinarySearch(view.Dates, d.Date)
			v := analytics.ChangePct(item.StartClose, d.Price)
			item.Values[at] = &v
		}
	}
	return view, nil
}
