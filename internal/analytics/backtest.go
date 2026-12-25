package analytics

import (
	"errors"
	"fmt"
	"math"
	"time"

	"github.com/1ncarnati0n/PBai_backEnd/internal/domain"
)

// Backtests measure statistics over decades, not money owed, so they use
// floats. Whoever shows a result rounds it.

// tradeLag is how many trading days after the close a decision was made on it
// is carried out, at that later day's close.
const tradeLag = 1

// staleDays is the longest a price is carried over days it was not published.
const staleDays = 14

// Market is what each asset did on each US trading day.
type Market struct {
	Dates  []string
	Assets map[domain.BacktestAsset]AssetHistory
	FX     []float64 // won per dollar at each date; 0 before the first rate
}

type AssetHistory struct {
	First  int       // Level is known from here
	Level  []float64 // with everything paid out reinvested, in dollars
	Income []float64 // part of the day's return that was interest; nil for stocks, whose data does not say
}

// NewMarket puts the published series on one calendar: that of US stocks, up
// to the last month whose bill rate is known.
func NewMarket(raw map[domain.HistoryKey][]domain.HistoryPoint) (Market, error) {
	bills := map[string]float64{}
	for _, p := range raw[domain.HistoryBill] {
		bills[p.Date[:7]] = p.Value / 100
	}
	m := Market{Assets: map[domain.BacktestAsset]AssetHistory{}}
	usDates, us, bill := total(raw[domain.HistoryUSExcess], bills)
	if len(usDates) == 0 {
		return m, errors.New("no US stock history")
	}
	m.Dates = usDates
	interest := make([]float64, len(bill))
	for i := range bill {
		interest[i] = bill[i]
	}
	m.Assets[domain.USStock] = AssetHistory{Level: compound(us)}
	m.Assets[domain.USBill] = AssetHistory{Level: compound(bill), Income: interest}

	if dates, r, _ := total(raw[domain.HistoryExUSExcess], bills); len(dates) > 0 {
		h, err := m.place(dates, compound(r))
		if err != nil {
			return m, fmt.Errorf("stocks outside the US: %w", err)
		}
		m.Assets[domain.ExUSStock] = h
	}
	if y := raw[domain.HistoryUS10Y]; len(y) > 1 {
		dates, level, coupon := tenYear(y)
		h, err := m.place(dates, level)
		if err != nil {
			return m, fmt.Errorf("ten-year bonds: %w", err)
		}
		// Interest is counted on the same days as the price it belongs to.
		paid, err := m.place(dates, coupon)
		if err != nil {
			return m, err
		}
		h.Income = make([]float64, len(m.Dates))
		for i := h.First + 1; i < len(m.Dates); i++ {
			h.Income[i] = paid.Level[i] - paid.Level[i-1]
		}
		m.Assets[domain.USBond] = h
	}
	var dates []string
	var rates []float64
	for _, p := range raw[domain.HistoryUSDKRW] {
		dates, rates = append(dates, p.Date), append(rates, p.Value)
	}
	if len(dates) > 0 {
		h, err := m.place(dates, rates)
		if err != nil {
			return m, fmt.Errorf("exchange rate: %w", err)
		}
		m.FX = h.Level
	}
	return m, nil
}

// total adds the bill's return to the excess return. The daily file rounds the
// bill to 0.01% a day, up to about 1% a year, so the monthly figure is spread
// over the month's days instead. It stops at the first month without one.
func total(excess []domain.HistoryPoint, bills map[string]float64) (dates []string, all, bill []float64) {
	days := map[string]int{}
	for _, p := range excess {
		days[p.Date[:7]]++
	}
	for _, p := range excess {
		month := p.Date[:7]
		b, ok := bills[month]
		if !ok {
			break
		}
		r := math.Pow(1+b, 1/float64(days[month])) - 1
		dates, all, bill = append(dates, p.Date), append(all, p.Value/100+r), append(bill, r)
	}
	return dates, all, bill
}

func compound(returns []float64) []float64 {
	level, v := make([]float64, len(returns)), 1.0
	for i, r := range returns {
		v *= 1 + r
		level[i] = v
	}
	return level
}

// tenYear estimates what holding a ten-year Treasury returned from its yield
// alone: each day a bond bought at par is priced at the next day's yield, and
// earns its coupon for the days between. coupon is the running sum of that.
func tenYear(yields []domain.HistoryPoint) (dates []string, level, coupon []float64) {
	v, paid := 1.0, 0.0
	for i, p := range yields {
		if i > 0 {
			years := float64(daysBetween(yields[i-1].Date, p.Date)) / 365.25
			c, y := yields[i-1].Value/100, p.Value/100
			left := math.Pow(1+y/2, -2*(10-years))
			price := left + c*(10-years)
			if y > 0 {
				price = c/y*(1-left) + left
			}
			v *= price + c*years
			paid += c * years
		}
		dates, level, coupon = append(dates, p.Date), append(level, v), append(coupon, paid)
	}
	return dates, level, coupon
}

// place reads the series at each of the market's dates: the latest value on or before it.
func (m Market) place(dates []string, values []float64) (AssetHistory, error) {
	h := AssetHistory{First: len(m.Dates), Level: make([]float64, len(m.Dates))}
	k := -1
	for i, day := range m.Dates {
		for k+1 < len(dates) && dates[k+1] <= day {
			k++
		}
		if k < 0 {
			continue
		}
		if daysBetween(dates[k], day) > staleDays {
			return h, fmt.Errorf("nothing between %s and %s", dates[k], day)
		}
		h.First, h.Level[i] = min(h.First, i), values[k]
	}
	return h, nil
}

func daysBetween(from, to string) int {
	a, _ := time.Parse(time.DateOnly, from)
	b, _ := time.Parse(time.DateOnly, to)
	return int(b.Sub(a).Hours() / 24)
}

// monthEnd: a later day of the next month exists, so this was the last one.
func (m Market) monthEnd(i int) bool {
	return i+1 < len(m.Dates) && m.Dates[i+1][:7] != m.Dates[i][:7]
}

func (m Market) yearEnd(i int) bool {
	return i+1 < len(m.Dates) && m.Dates[i+1][:4] != m.Dates[i][:4]
}

// Rules is a strategy: fixed weights, how often they are restored, and
// whether an asset below its average is swapped for bills.
type Rules struct {
	Weights     map[domain.BacktestAsset]float64 // fractions adding up to 1
	Rebalance   string                           // none, monthly or yearly
	TrendMonths int
}

type Costs struct {
	Trade                              float64 // fraction of each amount traded
	GainsTax, IncomeTax, DividendYield float64
	Deduction                          float64 // yearly, as a fraction of the starting money
}

// Untaxed keeps the trading cost only.
func (c Costs) Untaxed() Costs { return Costs{Trade: c.Trade} }

// Path is a strategy's value at each close, 1 at the first.
type Path struct {
	Start    int       // index into the market's dates
	Values   []float64 // before the tax due on selling everything at the end
	End      float64   // after it
	Turnover float64   // bought and sold, over two, as a multiple of what was held then
}

// Earliest is the first day the rules can be followed from: every asset is
// known, and with a trend rule its average as well.
func (m Market) Earliest(r Rules, krw bool) (int, bool) {
	first := 0
	for a, w := range r.Weights {
		if w == 0 {
			continue
		}
		h, ok := m.Assets[a]
		if !ok || h.First == len(m.Dates) {
			return 0, false
		}
		start := h.First
		if r.TrendMonths > 0 && a != domain.USBill {
			ends := 0
			for ; start < len(m.Dates) && ends < r.TrendMonths; start++ {
				if m.monthEnd(start) {
					ends++
				}
			}
			start += tradeLag - 1
		}
		first = max(first, start)
	}
	if krw {
		for first < len(m.Dates) && (m.FX == nil || m.FX[first] == 0) {
			first++
		}
	}
	return first, first < len(m.Dates)-1
}

// Simulate holds the rules from the close of start to the close of end.
func (m Market) Simulate(r Rules, c Costs, krw bool, start, end int) Path {
	return m.simulate(r, c, krw, start, end, tradeLag)
}

func (m Market) simulate(r Rules, c Costs, krw bool, start, end, lag int) Path {
	assets := r.assets()
	held, basis := make([]float64, len(assets)), make([]float64, len(assets))
	// What to hold by the last month end the decision could have been made on.
	target := func(i int) []float64 { return m.wanted(r, assets, m.lastMonthEnd(i-lag)) }

	now := target(start)
	copy(held, now)
	copy(basis, now)
	p := Path{Start: start, Values: []float64{1}}
	realised := 0.0 // this year
	pay := func(v float64) float64 {
		if due := c.GainsTax * (realised - c.Deduction); due > 0 && v > 0 {
			keep := math.Max(0, 1-due/v)
			for k := range held {
				held[k], basis[k] = held[k]*keep, basis[k]*keep
			}
			v *= keep
		}
		realised = 0
		return v
	}
	for i := start + 1; i <= end; i++ {
		rate := 1.0
		if krw {
			rate = m.FX[i] / m.FX[i-1]
		}
		v := 0.0
		for k, a := range assets {
			h := m.Assets[a]
			paid := c.DividendYield / 252
			if h.Income != nil {
				paid = h.Income[i]
			}
			if c.IncomeTax == 0 {
				paid = 0 // without tax it does not matter what was paid out
			}
			income := held[k] * rate * math.Max(0, paid)
			held[k] = held[k]*h.Level[i]/h.Level[i-1]*rate - income*c.IncomeTax
			basis[k] += income * (1 - c.IncomeTax)
			v += held[k]
		}
		if v <= 0 {
			v = 0
		}
		if at := i - lag; at >= start && m.monthEnd(at) {
			want := target(i)
			changed := false
			for k := range want {
				changed = changed || want[k] != now[k]
			}
			if changed || r.Rebalance == "monthly" || (r.Rebalance == "yearly" && m.yearEnd(at)) {
				// Swapping one asset for bills leaves the others alone unless it is also time to rebalance.
				goal := want
				if changed && r.Rebalance != "monthly" && !(r.Rebalance == "yearly" && m.yearEnd(at)) {
					goal = moved(held, now, want, v)
				}
				traded := 0.0
				for k := range held {
					to := goal[k] * v
					if to < held[k] {
						sold := 1 - to/held[k]
						realised += sold * (held[k] - basis[k])
						basis[k] *= 1 - sold
					} else {
						basis[k] += to - held[k]
					}
					traded += math.Abs(to - held[k])
					held[k] = to
				}
				// Each side is charged: swapping everything costs twice the rate.
				fee := c.Trade * traded
				if v > 0 {
					p.Turnover += traded / 2 / v
					for k := range held {
						held[k] *= 1 - fee/v
					}
				}
				realised -= fee
				v -= fee
				now = want
			}
		}
		if i == end {
			p.Values = append(p.Values, v)
			for k := range held {
				realised += held[k] - basis[k]
			}
			p.End = pay(v)
			break
		}
		if m.yearEnd(i) {
			v = pay(v)
		}
		p.Values = append(p.Values, v)
	}
	return p
}

// assets are what the rules can hold, in a fixed order: adding floats in map order would vary.
func (r Rules) assets() []domain.BacktestAsset {
	var out []domain.BacktestAsset
	for _, a := range domain.BacktestAssets {
		if r.Weights[a] > 0 || (a == domain.USBill && r.TrendMonths > 0) {
			out = append(out, a)
		}
	}
	return out
}

// lastMonthEnd is the newest one at or before i; 0 when there is none.
func (m Market) lastMonthEnd(i int) int {
	for i > 0 && !m.monthEnd(i) {
		i--
	}
	return max(i, 0)
}

// wanted is what to hold by the closes up to decided, a month's last day.
func (m Market) wanted(r Rules, assets []domain.BacktestAsset, decided int) []float64 {
	out, bills := make([]float64, len(assets)), 0.0
	for k, a := range assets {
		w := r.Weights[a]
		if r.TrendMonths > 0 && a != domain.USBill && !m.above(a, decided, r.TrendMonths) {
			bills, w = bills+w, 0
		}
		out[k] = w
	}
	if bills > 0 {
		for k, a := range assets {
			if a == domain.USBill {
				out[k] += bills
			}
		}
	}
	return out
}

// moved turns a change of the wanted weights into one of what is held: an
// asset that is dropped is sold whole, and one taken back is bought with its
// weight's share of the bills held in its place.
func moved(held, was, want []float64, v float64) []float64 {
	goal := make([]float64, len(held))
	freed, needed := 0.0, 0.0
	for k := range held {
		goal[k] = held[k] / v
		if want[k] < was[k] {
			part := 1 - want[k]/was[k]
			freed += goal[k] * part
			goal[k] *= 1 - part
		} else {
			needed += want[k] - was[k]
		}
	}
	for k := range held {
		if want[k] > was[k] {
			goal[k] += freed * (want[k] - was[k]) / needed
		}
	}
	return goal
}

// above: the asset closed the month higher than the average of its last months' closes, that one included.
func (m Market) above(a domain.BacktestAsset, i, months int) bool {
	level := m.Assets[a].Level
	sum, n := 0.0, 0
	for k := i; k >= m.Assets[a].First && n < months; k-- {
		if k == i || m.monthEnd(k) {
			sum += level[k]
			n++
		}
	}
	return n == months && level[i] > sum/float64(n)
}
