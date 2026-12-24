package app

import (
	"context"
	"fmt"
	"sync"
	"time"

	"github.com/shopspring/decimal"

	"github.com/1ncarnati0n/PBai_backEnd/internal/analytics"
	"github.com/1ncarnati0n/PBai_backEnd/internal/classify"
	"github.com/1ncarnati0n/PBai_backEnd/internal/domain"
	"github.com/1ncarnati0n/PBai_backEnd/internal/marketdata"
)

// recentAge is how long closes are served from memory: only a new day changes them.
const recentAge = time.Hour

// RecentView is a small picture of the last months, for a row of a list.
type RecentView struct {
	From      string            `json:"from" doc:"Date of the first close"`
	To        string            `json:"to" doc:"Date of the last close"`
	Closes    []decimal.Decimal `json:"closes" doc:"Finished trading days, oldest first"`
	ReturnPct decimal.Decimal   `json:"returnPct" doc:"Last close over the first, less one, in percent"`
}

type recentCloses struct {
	mu   sync.Mutex
	kept map[classify.Key]keptCloses
}

type keptCloses struct {
	at   time.Time
	view RecentView
}

// Recent reads about three months of closes from the provider and stores
// nothing: a whole watchlist, daily, would otherwise fill the database.
func (c *Charts) Recent(ctx context.Context, m domain.Market, code string) (RecentView, error) {
	if c.reader == nil {
		return RecentView{}, ErrUnavailable
	}
	k, at := classify.KeyOf(m, code), c.now().UTC()
	c.recent.mu.Lock()
	for key, v := range c.recent.kept {
		if at.Sub(v.at) >= recentAge {
			delete(c.recent.kept, key)
		}
	}
	kept, ok := c.recent.kept[k]
	c.recent.mu.Unlock()
	if ok {
		return kept.view, nil
	}
	ctx, cancel := context.WithTimeout(ctx, captureTimeout)
	defer cancel()
	set, err := c.reader.RecentBars(ctx, k.Market, k.Code)
	if err != nil {
		return RecentView{}, err
	}
	set.Market, set.CapturedAt = k.Market, at
	unfinished, err := set.LastUnfinished()
	if err != nil {
		return RecentView{}, err
	}
	bars := set.Bars
	if unfinished {
		bars = bars[:len(bars)-1]
	}
	if len(bars) == 0 {
		return RecentView{}, fmt.Errorf("%w: 끝난 거래일이 없습니다", ErrInvalid)
	}
	bars = bars[max(0, len(bars)-(marketdata.RecentCount-1)):]
	v := RecentView{From: bars[0].Date, To: bars[len(bars)-1].Date, ReturnPct: analytics.ChangePct(bars[0].Close, bars[len(bars)-1].Close)}
	for _, b := range bars {
		v.Closes = append(v.Closes, b.Close)
	}
	c.recent.mu.Lock()
	defer c.recent.mu.Unlock()
	if c.recent.kept == nil {
		c.recent.kept = map[classify.Key]keptCloses{}
	}
	c.recent.kept[k] = keptCloses{at: at, view: v}
	return v, nil
}
