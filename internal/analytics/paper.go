package analytics

import (
	"errors"

	"github.com/1ncarnati0n/PBai_backEnd/internal/domain"
)

// ErrShortHistory: the prices do not reach back far enough for the rules.
var ErrShortHistory = errors.New("not enough price history")

// Paper follows a strategy forward on recorded prices. It uses the backtest's
// own engine, so the two cannot drift apart in how they decide or trade.
type Paper struct {
	market Market
	rules  Rules
	start  int
}

// Assets are what must have a price every day.
func (r Rules) Assets() []domain.BacktestAsset { return r.assets() }

// NewPaper takes one level per asset for each date. The run starts at the
// close of dates[start], holding what the month end before it called for.
func NewPaper(r Rules, dates []string, levels map[domain.BacktestAsset][]float64, start int) (Paper, error) {
	p := Paper{market: Market{Dates: dates, Assets: map[domain.BacktestAsset]AssetHistory{}}, rules: r, start: start}
	for _, a := range r.assets() {
		if len(levels[a]) != len(dates) {
			return p, errors.New("a price is missing for " + string(a))
		}
		p.market.Assets[a] = AssetHistory{Level: levels[a]}
	}
	if first, _ := p.market.Earliest(r, false); first > start || start >= len(dates) {
		return p, ErrShortHistory
	}
	return p, nil
}

// Values are 1 at the start and one a day since, after trading costs.
func (p Paper) Values(cost float64) []float64 {
	if p.start == len(p.market.Dates)-1 {
		return []float64{1}
	}
	return p.market.Simulate(p.rules, Costs{Trade: cost}, false, p.start, len(p.market.Dates)-1).Values
}

// PaperDecision is what a month's last close called for.
type PaperDecision struct {
	Date      string
	Weights   map[domain.BacktestAsset]float64
	Changed   bool // from the month before
	Rebalance bool // time to restore the weights even if they are the same
}

// Decisions are made at every month end from the start on. closed says that
// the newest day is a month's last one, which its prices alone cannot tell.
func (p Paper) Decisions(closed bool) []PaperDecision {
	m := p.market
	at := func(i int) []float64 { return m.wanted(p.rules, p.rules.assets(), i) }
	last := len(m.Dates) - 1
	var out []PaperDecision
	for i := p.start; i <= last; i++ {
		if !m.monthEnd(i) && (i != last || !closed) {
			continue
		}
		now, before := at(i), at(m.lastMonthEnd(i-1))
		d := PaperDecision{Date: m.Dates[i], Weights: map[domain.BacktestAsset]float64{}}
		for k, a := range p.rules.assets() {
			if now[k] > 0 {
				d.Weights[a] = now[k]
			}
			d.Changed = d.Changed || now[k] != before[k]
		}
		d.Rebalance = p.rules.Rebalance == "monthly" || p.rules.Rebalance == "yearly" && m.Dates[i][5:7] == "12"
		out = append(out, d)
	}
	return out
}

// Decide is what the strategy would have held after the last trading day of
// month (2006-01); false when the market does not cover it.
func (m Market) Decide(r Rules, month string) (map[domain.BacktestAsset]float64, bool) {
	for i := len(m.Dates) - 1; i >= 0; i-- {
		if m.Dates[i][:7] != month {
			continue
		}
		if first, ok := m.Earliest(r, false); !m.monthEnd(i) || !ok || first > i {
			return nil, false
		}
		out := map[domain.BacktestAsset]float64{}
		for k, w := range m.wanted(r, r.assets(), i) {
			if w > 0 {
				out[r.assets()[k]] = w
			}
		}
		return out, true
	}
	return nil, false
}

// powerSquared is (1.645+0.8416)²: a one-sided test at 5% that finds a true
// edge four times out of five.
const powerSquared = 6.183

// YearsToTell is how long results must be watched before they could show the
// edge is real, taking half of what the backtest found: published edges have
// shrunk by about that much. 0 when there was no edge to begin with.
func (e Edge) YearsToTell() float64 {
	if e.Ratio <= 0 {
		return 0
	}
	half := e.Ratio / 2 // a month
	return powerSquared / (half * half) / 12
}

// Holding is what the newest month end called for, and which day that was.
func (p Paper) Holding(closed bool) (string, map[domain.BacktestAsset]float64) {
	m, last := p.market, len(p.market.Dates)-1
	i := last
	if !closed {
		i = m.lastMonthEnd(last)
	}
	out := map[domain.BacktestAsset]float64{}
	for k, w := range m.wanted(p.rules, p.rules.assets(), i) {
		if w > 0 {
			out[p.rules.assets()[k]] = w
		}
	}
	return m.Dates[i], out
}
