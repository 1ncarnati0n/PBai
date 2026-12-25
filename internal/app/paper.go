package app

import (
	"context"
	"errors"
	"fmt"
	"math"
	"slices"
	"strings"
	"time"

	"github.com/shopspring/decimal"

	"github.com/1ncarnati0n/PBai_backEnd/internal/analytics"
	"github.com/1ncarnati0n/PBai_backEnd/internal/domain"
	"github.com/1ncarnati0n/PBai_backEnd/internal/marketdata"
)

// The funds all trade in New York.
var newYork = func() *time.Location {
	z, err := domain.MarketUS.Zone()
	if err != nil {
		panic(err)
	}
	return z
}()

const (
	// revisedBy is a change of a day's return that rounded prices cannot explain.
	revisedBy = 0.0005
	// replayedTo is how closely the same records must give the same value again.
	replayedTo = 1e-9
)

// prices are finished closes by date.
type prices struct {
	dates []string // any fund has one
	close map[domain.BacktestAsset]map[string]float64
	mock  bool
}

func (p prices) missing(c *course, date string) []domain.BacktestAsset {
	var out []domain.BacktestAsset
	for _, i := range c.Instruments {
		if p.close[i.Asset][date] == 0 {
			out = append(out, i.Asset)
		}
	}
	return out
}

func (s *Strategies) prices(ctx context.Context, c *course, recent bool) (prices, error) {
	p := prices{close: map[domain.BacktestAsset]map[string]float64{}}
	if s.reader == nil {
		return p, ErrUnavailable
	}
	dates := map[string]bool{}
	for _, i := range c.Instruments {
		at := s.now().UTC() // first: a bar read just before the close must not pass as finished
		read := s.reader.DailyBars
		if recent {
			read = s.reader.RecentBars
		}
		set, err := read(ctx, i.Market, i.Code)
		if err != nil {
			return p, fmt.Errorf("%s: %w", i.Code, err)
		}
		set.Market, set.CapturedAt = i.Market, at
		open, err := set.LastUnfinished()
		if err != nil {
			return p, err
		}
		if open {
			set.Bars = set.Bars[:len(set.Bars)-1]
		}
		p.mock = p.mock || set.Provider == "mock"
		p.close[i.Asset] = map[string]float64{}
		for _, b := range set.Bars {
			p.close[i.Asset][b.Date], dates[b.Date] = b.Close.InexactFloat64(), true
		}
	}
	p.dates = sortedKeys(dates)
	return p, nil
}

// paperRecord is every price a paper run has seen, as it was seen.
type paperRecord struct {
	dates  []string
	levels map[domain.BacktestAsset][]float64
	start  int
	days   []domain.PaperDay
}

func (s *Strategies) recorded(ctx context.Context, c *course) (paperRecord, error) {
	r := paperRecord{dates: slices.Clone(c.paper.Dates), levels: map[domain.BacktestAsset][]float64{}, start: len(c.paper.Dates) - 1}
	for _, i := range c.Instruments {
		r.levels[i.Asset] = slices.Clone(c.paper.Levels[i.Asset])
	}
	days, err := s.store.PaperDays(ctx, c.ID)
	for _, d := range days {
		r.add(d)
	}
	return r, err
}

func (r *paperRecord) add(d domain.PaperDay) {
	r.days, r.dates = append(r.days, d), append(r.dates, d.Date)
	for a := range r.levels {
		r.levels[a] = append(r.levels[a], d.Levels[a])
	}
}

func (r paperRecord) last() string { return r.dates[len(r.dates)-1] }

func (r paperRecord) paper(c *course) (analytics.Paper, error) {
	return analytics.NewPaper(rulesOf(c.Card.Spec), r.dates, r.levels, r.start)
}

// monthClosed: no trading day of last's month is still to come.
func monthClosed(last string, now time.Time) bool {
	day, err := time.Parse(time.DateOnly, last)
	if err != nil {
		return false
	}
	next := day.AddDate(0, 0, 1)
	for next.Weekday() == time.Saturday || next.Weekday() == time.Sunday {
		next = next.AddDate(0, 0, 1)
	}
	// A holiday at the month's end is only known to be one once the month is over.
	return next.Month() != day.Month() || now.In(newYork).Format("2006-01") > last[:7]
}

// lastClose is the newest weekday whose trading was over at now. It may have been a holiday.
func lastClose(now time.Time) string {
	day := now.In(newYork)
	if day.Hour() < 20 {
		day = day.AddDate(0, 0, -1)
	}
	for day.Weekday() == time.Saturday || day.Weekday() == time.Sunday {
		day = day.AddDate(0, 0, -1)
	}
	return day.Format(time.DateOnly)
}

// Advance records the trading days since the last time for every run that is
// followed. It is cheap when there is nothing new, so it can be called often.
func (s *Strategies) Advance(ctx context.Context) error {
	s.mu.Lock()
	defer s.mu.Unlock()
	all, err := s.read(ctx)
	if err != nil {
		return err
	}
	var errs []error
	for _, c := range all.all {
		if all.follows(c) {
			if err := s.advance(ctx, c); err != nil {
				errs = append(errs, fmt.Errorf("strategy %s: %w", c.ID, err))
			}
		}
	}
	_, err = s.settled(ctx)
	return errors.Join(append(errs, err)...)
}

func (s *Strategies) advance(ctx context.Context, c *course) error {
	r, err := s.recorded(ctx, c)
	if err != nil {
		return err
	}
	now := s.now()
	var events []domain.StrategyEvent
	known := len(r.days)
	if lastClose(now) > r.last() && now.Sub(s.looked[c.ID]) >= paperRetry {
		p, err := s.prices(ctx, c, true)
		if err != nil {
			return err
		}
		if len(p.missing(c, r.last())) > 0 { // away for longer than the short download
			if p, err = s.prices(ctx, c, false); err != nil {
				return err
			}
			if m := p.missing(c, r.last()); len(m) > 0 {
				return fmt.Errorf("%w: no price of %v on %s to go on from", marketdata.ErrUpstream, m, r.last())
			}
		}
		events = append(events, s.compare(c, r, p)...)
		joint := r.last()
		scale := map[domain.BacktestAsset]float64{} // a split since then rescales every price of the download
		for a, l := range r.levels {
			scale[a] = l[len(l)-1] / p.close[a][joint]
		}
		for _, date := range p.dates {
			if date <= joint {
				continue
			}
			if m := p.missing(c, date); len(m) > 0 {
				// Never skipped: a day left out would change every value after it.
				if !slices.ContainsFunc(c.gaps, func(g gapEvent) bool { return g.Date == date }) {
					events = append(events, s.event(c.ID, domain.StrategyGap, gapEvent{date, m}))
				}
				break
			}
			d := domain.PaperDay{StrategyID: c.ID, Date: date, RecordedAt: now.UTC(), Levels: map[domain.BacktestAsset]float64{}}
			for a := range r.levels {
				d.Levels[a] = p.close[a][date] * scale[a]
			}
			r.add(d)
		}
		if len(r.days) == known {
			s.looked[c.ID] = now // a holiday, or a price still to come
		} else {
			delete(s.looked, c.ID)
		}
	}

	paper, err := r.paper(c)
	if err != nil {
		return err
	}
	fresh := r.days[known:]
	if len(fresh) > 0 {
		values := paper.Values(costOf(c))
		for i := range fresh {
			fresh[i].Value = values[known+1+i]
		}
	}
	for _, d := range paper.Decisions(monthClosed(r.last(), now)) {
		if !slices.ContainsFunc(c.decisions, func(x PaperDecision) bool { return x.Date == d.Date }) {
			events = append(events, s.event(c.ID, domain.StrategyDecision, decisionEvent{d.Date, toWeights(d.Weights), d.Changed, d.Rebalance, d.Date != r.last()}))
		}
	}
	if len(events) == 0 && len(fresh) == 0 {
		return nil
	}
	return s.store.AddStrategyRecords(ctx, events, fresh)
}

func costOf(c *course) float64 { return c.Card.Spec.CostPct.InexactFloat64() / 100 }

// compare finds recorded days whose return the provider now tells differently.
func (s *Strategies) compare(c *course, r paperRecord, p prices) []domain.StrategyEvent {
	var out []domain.StrategyEvent
	for k := r.start + 1; k < len(r.dates); k++ {
		for _, i := range c.Instruments {
			before, after, l := p.close[i.Asset][r.dates[k-1]], p.close[i.Asset][r.dates[k]], r.levels[i.Asset]
			if before == 0 || after == 0 {
				continue
			}
			was, is := l[k]/l[k-1]-1, after/before-1
			told := slices.ContainsFunc(c.revised, func(x revisedEvent) bool { return x.Date == r.dates[k] && x.Asset == i.Asset })
			if math.Abs(was-is) > revisedBy && !told {
				out = append(out, s.event(c.ID, domain.StrategyRevised, revisedEvent{r.dates[k], i.Asset, was, is}))
			}
		}
	}
	return out
}

func (s *Strategies) paperView(ctx context.Context, c *course) (PaperView, error) {
	r, err := s.recorded(ctx, c)
	if err != nil {
		return PaperView{}, err
	}
	paper, err := r.paper(c)
	if err != nil {
		return PaperView{}, err
	}
	now := s.now()
	v := PaperView{From: r.dates[r.start], To: r.last(), Mock: c.paper.Mock, Dates: r.dates[r.start:], Decisions: []PaperDecision{}}
	top, last := 1.0, 1.0
	show := func(x float64) decimal.Decimal { return decimal.NewFromFloat(x * 100).Round(2) }
	v.Values = append(v.Values, show(1))
	for _, d := range r.days {
		last, top = d.Value, max(top, d.Value)
		v.Values = append(v.Values, show(d.Value))
	}
	v.ChangePct, v.DrawdownPct = show(last-1), show(last/top-1)
	for _, d := range slices.Backward(c.decisions) {
		v.Decisions = append(v.Decisions, d)
	}
	closed := monthClosed(r.last(), now)
	date, holding := paper.Holding(closed)
	v.HoldingFrom, v.Holding = date, toWeights(holding)

	add := func(id, label, state, detail string) {
		v.Checks = append(v.Checks, PaperCheck{id, label, state, detail})
	}
	from, _ := time.Parse(time.DateOnly, v.From)
	until := from.AddDate(0, paperMonths, 0).Format(time.DateOnly)
	state := "ok"
	if v.To < until {
		state = "wait"
	}
	add("time", fmt.Sprintf("%d개월 넘게 돌림", paperMonths), state, fmt.Sprintf("%s부터 거래일 %d일을 적었습니다. %s까지 채워야 합니다", v.From, len(r.days), until))

	onTime := 0
	for _, d := range c.decisions {
		if !d.Late {
			onTime++
		}
	}
	state = "ok"
	if onTime < paperDecisions {
		state = "wait"
	}
	add("decisions", fmt.Sprintf("월말 판단을 제때 %d번", paperDecisions), state, fmt.Sprintf("제때 %d번, 늦게 %d번 적었습니다. 서버가 꺼져 있으면 늦습니다", onTime, len(c.decisions)-onTime))

	differs := replay(paper, r, c, closed)
	state = "ok"
	detail := "적어 둔 가격으로 다시 계산해도 값과 판단이 같습니다"
	if len(differs) > 0 {
		state, detail = "bad", fmt.Sprintf("다시 계산하니 %d군데가 다릅니다. 처음은 %s", len(differs), differs[0])
	}
	add("replay", "다시 계산해도 같음", state, detail)

	state, detail = "ok", "빠진 거래일이 없습니다"
	for _, g := range c.gaps {
		if g.Date > r.last() {
			state, detail = "bad", fmt.Sprintf("%s의 %s 가격이 없어 기록을 멈췄습니다", g.Date, missingNames(g.Missing))
		}
	}
	if end, _ := time.ParseInLocation(time.DateOnly, r.last(), newYork); state == "ok" && now.Sub(end) > paperStale {
		state, detail = "bad", fmt.Sprintf("%s 뒤로 가격을 받지 못했습니다", r.last())
	}
	if n := len(c.gaps); state == "ok" && n > 0 {
		detail = fmt.Sprintf("빠졌던 %d일을 나중에 모두 채웠습니다", n)
	}
	add("data", "빠진 자료 없음", state, detail)

	state, detail = "ok", "적어 둔 날의 가격이 나중에 바뀐 적이 없습니다"
	if n := len(c.revised); n > 0 {
		x := c.revised[n-1]
		state, detail = "note", fmt.Sprintf("제공처가 나중에 %d번 고쳤습니다. 마지막은 %s %s, 하루 %+.2f%% → %+.2f%%. 기록은 처음 본 값 그대로입니다", n, x.Date, backtestAssets[x.Asset].label, x.Was*100, x.Now*100)
	}
	add("revised", "가격이 바뀌지 않음", state, detail)

	if c.Card.Spec.TrendMonths > 0 && len(c.decisions) > 0 && !c.paper.Mock {
		if state, detail, err = s.official(ctx, c); err != nil {
			return v, err
		}
		if state != "" {
			add("official", "백테스트 자료로도 같은 판단", state, detail)
		}
	}
	v.Ready = !slices.ContainsFunc(v.Checks, func(c PaperCheck) bool { return c.State == "wait" || c.State == "bad" })
	return v, nil
}

// replay calculates everything again from the recorded prices and lists the days that differ.
func replay(p analytics.Paper, r paperRecord, c *course, closed bool) []string {
	var out []string
	values := p.Values(costOf(c))
	for i, d := range r.days {
		if math.Abs(values[i+1]/d.Value-1) > replayedTo {
			out = append(out, d.Date)
		}
	}
	again := map[string][]BacktestWeight{}
	for _, d := range p.Decisions(closed) {
		again[d.Date] = toWeights(d.Weights)
	}
	for _, d := range c.decisions {
		if !sameWeights(again[d.Date], d.Weights) {
			out = append(out, d.Date)
		}
	}
	return out
}

// official makes the same decisions on the backtest's data, which has the
// dividends the funds' prices lack. It comes out a month or two later.
func (s *Strategies) official(ctx context.Context, c *course) (state, detail string, err error) {
	m, sources, err := s.backtests.load(ctx)
	if errors.Is(err, ErrNotFound) || slices.ContainsFunc(sources, func(x HistorySource) bool { return x.Provider == "mock" }) {
		return "", "", nil
	}
	if err != nil {
		return "", "", err
	}
	compared, differ := 0, []string{}
	for _, d := range c.decisions {
		if w, ok := m.Decide(rulesOf(c.Card.Spec), d.Date[:7]); ok {
			compared++
			if !sameWeights(toWeights(w), d.Weights) {
				differ = append(differ, d.Date[:7])
			}
		}
	}
	switch {
	case compared == 0:
		return "note", "견줄 달의 자료가 아직 없습니다. 한두 달 늦게 나오고, 백테스트 화면에서 새로 받습니다", nil
	case len(differ) > 0:
		return "note", fmt.Sprintf("%d번 가운데 %d번이 달랐습니다(%s). ETF 가격에는 분배금이 빠져 있어 평균 가까이에서는 갈릴 수 있습니다", compared, len(differ), strings.Join(differ, ", ")), nil
	}
	return "ok", fmt.Sprintf("견줄 수 있는 %d번이 모두 같았습니다", compared), nil
}
