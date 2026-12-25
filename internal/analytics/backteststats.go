package analytics

import "math"

// BacktestStats describes a path. Percentages are in percent.
type BacktestStats struct {
	Multiple, CAGR            float64
	Volatility, Sharpe        float64 // from monthly returns; Sharpe is over bills
	MaxDrawdown               float64 // between daily closes
	PeakDate, TroughDate      string
	Underwater                int // longest run of month ends below an earlier one
	WorstYear                 float64
	WorstYearName             string // calendar years only; empty when none is whole
	Turnover                  float64
	FirstHalf, SecondHalfCAGR float64
}

// Monthly picks the path's value at its start and at each month end; the last day counts as one.
func (m Market) Monthly(p Path) (dates []string, values []float64) {
	for i, v := range p.Values {
		day := p.Start + i
		if i == 0 || i == len(p.Values)-1 || m.monthEnd(day) {
			dates, values = append(dates, m.Dates[day]), append(values, v)
		}
	}
	return dates, values
}

// Describe measures a path; bills is the same period in bills alone.
func (m Market) Describe(p, bills Path) BacktestStats {
	dates, v := m.Monthly(p)
	_, b := m.Monthly(bills)
	n := len(v) - 1
	years := float64(n) / 12
	s := BacktestStats{Multiple: p.End, CAGR: yearly(p.End, years), Turnover: p.Turnover / years * 100}
	s.FirstHalf = yearly(v[n/2]/v[0], float64(n/2)/12)
	s.SecondHalfCAGR = yearly(p.End/v[n/2], float64(n-n/2)/12)

	r, over := changes(v), changes(v)
	for i, x := range changes(b) {
		over[i] -= x
	}
	_, sd, _, _ := moments(r)
	s.Volatility = sd * math.Sqrt(12) * 100
	if mean, sd, _, _ := moments(over); sd > 1e-9 {
		s.Sharpe = mean / sd * math.Sqrt(12)
	}

	peak, at := p.Values[0], p.Start
	for i, x := range p.Values {
		if x > peak {
			peak, at = x, p.Start+i
		}
		if fall := (x/peak - 1) * 100; fall < s.MaxDrawdown {
			s.MaxDrawdown, s.PeakDate, s.TroughDate = fall, m.Dates[at], m.Dates[p.Start+i]
		}
	}
	top, run := v[0], 0
	for _, x := range v[1:] {
		if run++; x >= top {
			top, run = x, 0
		}
		s.Underwater = max(s.Underwater, run)
	}
	last := -1 // the December, or the start at a year's end, a whole year is counted from
	for i, d := range dates {
		if d[5:7] != "12" {
			continue
		}
		if last >= 0 && i-last == 12 {
			if y := (v[i]/v[last] - 1) * 100; s.WorstYearName == "" || y < s.WorstYear {
				s.WorstYear, s.WorstYearName = y, d[:4]
			}
		}
		last = i
	}
	return s
}

func yearly(multiple, years float64) float64 {
	if multiple <= 0 {
		return -100
	}
	return (math.Pow(multiple, 1/years) - 1) * 100
}

func changes(v []float64) []float64 {
	out := make([]float64, len(v)-1)
	for i := range out {
		out[i] = v[i+1]/v[i] - 1
	}
	return out
}

func moments(x []float64) (mean, sd, skew, kurt float64) {
	n := float64(len(x))
	for _, v := range x {
		mean += v / n
	}
	var m2, m3, m4 float64
	for _, v := range x {
		d := v - mean
		m2, m3, m4 = m2+d*d/n, m3+d*d*d/n, m4+d*d*d*d/n
	}
	if m2 == 0 || n < 2 {
		return mean, 0, 0, 3
	}
	return mean, math.Sqrt(m2 * n / (n - 1)), m3 / math.Pow(m2, 1.5), m4 / (m2 * m2)
}

// Edge is a strategy's monthly return over what it is compared with.
type Edge struct {
	Months            int
	Ratio, Skew, Kurt float64 // Ratio is mean over deviation, a month
}

// EdgeOver compares two paths of the same months; false when they do not differ.
func (m Market) EdgeOver(p, than Path) (Edge, bool) {
	_, a := m.Monthly(p)
	_, b := m.Monthly(than)
	x, y := changes(a), changes(b)
	for i := range x {
		x[i] -= y[i]
	}
	mean, sd, skew, kurt := moments(x)
	if sd < 1e-9 || len(x) < 24 {
		return Edge{}, false
	}
	return Edge{Months: len(x), Ratio: mean / sd, Skew: skew, Kurt: kurt}, true
}

// Confidence is the deflated Sharpe ratio (Bailey and López de Prado, 2014)
// of the edge: how probable it is that the true one is above zero, given that
// it is the best of so many tries of which none may have had any. The spread
// between tries is taken as pure chance's, 1/(months-1).
func (e Edge) Confidence(tries int) float64 {
	n := float64(e.Months - 1)
	luck := 0.0
	if tries > 1 {
		const euler = 0.5772156649015329
		t := float64(tries)
		luck = ((1-euler)*quantile(1-1/t) + euler*quantile(1-1/(t*math.E))) / math.Sqrt(n)
	}
	spread := 1 - e.Skew*e.Ratio + (e.Kurt-1)/4*e.Ratio*e.Ratio
	return 0.5 * math.Erfc(-(e.Ratio-luck)*math.Sqrt(n/math.Max(spread, 1e-9))/math.Sqrt2)
}

func quantile(p float64) float64 { return math.Sqrt2 * math.Erfinv(2*p-1) }
