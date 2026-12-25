package indicator

import "math"

// The formulas work on float64 (ARCHITECTURE §2-2: statistics, not money) and
// use NaN for "unknown". Every result has the length of its input.

var nan = math.NaN()

func blank(n int) []float64 {
	out := make([]float64, n)
	for i := range out {
		out[i] = nan
	}
	return out
}

func zip(a, b []float64, f func(x, y float64) float64) []float64 {
	out := make([]float64, len(a))
	for i := range a {
		out[i] = f(a[i], b[i])
	}
	return out
}

// window calls f on each full window without unknowns.
func window(x []float64, n int, f func(w []float64) float64) []float64 {
	out := blank(len(x))
	known := 0
	for i, v := range x {
		if known++; math.IsNaN(v) {
			known = 0
		}
		if known >= n {
			out[i] = f(x[i-n+1 : i+1])
		}
	}
	return out
}

// mean of equal values is exactly that value: a rounding error would pass for a deviation.
func mean(w []float64) float64 {
	if lowest(w) == highest(w) {
		return w[0]
	}
	sum := 0.0
	for _, v := range w {
		sum += v
	}
	return sum / float64(len(w))
}

// squares is the sum of squared deviations from the mean.
func squares(w []float64) float64 {
	m, sum := mean(w), 0.0
	for _, v := range w {
		sum += (v - m) * (v - m)
	}
	return sum
}

func highest(w []float64) float64 {
	m := w[0]
	for _, v := range w {
		m = max(m, v)
	}
	return m
}

func lowest(w []float64) float64 {
	m := w[0]
	for _, v := range w {
		m = min(m, v)
	}
	return m
}

func sma(x []float64, n int) []float64 { return window(x, n, mean) }

func wma(x []float64, n int) []float64 {
	return window(x, n, func(w []float64) float64 {
		sum := 0.0
		for i, v := range w {
			sum += v * float64(i+1)
		}
		return sum / float64(n*(n+1)/2)
	})
}

// smooth starts from the mean of the first n known values and then moves the
// given share of the way to each new one.
func smooth(x []float64, n int, share float64) []float64 {
	out := blank(len(x))
	start := 0
	for start < len(x) && math.IsNaN(x[start]) {
		start++
	}
	if start+n > len(x) {
		return out
	}
	v := mean(x[start : start+n])
	out[start+n-1] = v
	for i := start + n; i < len(x); i++ {
		v += share * (x[i] - v)
		out[i] = v
	}
	return out
}

func ema(x []float64, n int) []float64    { return smooth(x, n, 2/float64(n+1)) }
func wilder(x []float64, n int) []float64 { return smooth(x, n, 1/float64(n)) }

func ratio(a, b []float64, scale float64) []float64 {
	return zip(a, b, func(x, y float64) float64 {
		if y == 0 {
			return nan
		}
		return x / y * scale
	})
}

func vwma(s Series, n int) []float64 {
	value := zip(s.Close, s.Volume, func(c, v float64) float64 { return c * v })
	return ratio(sma(value, n), sma(s.Volume, n), 1)
}

func typical(s Series) []float64 {
	out := make([]float64, len(s.Close))
	for i := range out {
		out[i] = (s.High[i] + s.Low[i] + s.Close[i]) / 3
	}
	return out
}

// spread is middle ± width.
func spread(middle, width []float64) [][]float64 {
	add := func(a, b float64) float64 { return a + b }
	sub := func(a, b float64) float64 { return a - b }
	return [][]float64{zip(middle, width, add), middle, zip(middle, width, sub)}
}

func scale(x []float64, k float64) []float64 {
	out := make([]float64, len(x))
	for i, v := range x {
		out[i] = v * k
	}
	return out
}

func bollinger(s Series, p []float64) [][]float64 {
	n := int(p[0])
	sd := window(s.Close, n, func(w []float64) float64 { return math.Sqrt(squares(w) / float64(n)) })
	return spread(sma(s.Close, n), scale(sd, p[1]))
}

func bandWidth(s Series, p []float64) [][]float64 {
	b := bollinger(s, p)
	return [][]float64{ratio(zip(b[0], b[2], func(u, l float64) float64 { return u - l }), b[1], 100)}
}

func percentB(s Series, p []float64) [][]float64 {
	b := bollinger(s, p)
	return [][]float64{ratio(
		zip(s.Close, b[2], func(c, l float64) float64 { return c - l }),
		zip(b[0], b[2], func(u, l float64) float64 { return u - l }), 1)}
}

func envelope(s Series, p []float64) [][]float64 {
	m := sma(s.Close, int(p[0]))
	return spread(m, scale(m, p[1]/100))
}

func keltner(s Series, p []float64) [][]float64 {
	return spread(ema(s.Close, int(p[0])), scale(atr(s, int(p[1])), p[2]))
}

func middle(s Series, n int) []float64 {
	return zip(window(s.High, n, highest), window(s.Low, n, lowest), func(h, l float64) float64 { return (h + l) / 2 })
}

func donchian(s Series, p []float64) [][]float64 {
	n := int(p[0])
	return [][]float64{window(s.High, n, highest), middle(s, n), window(s.Low, n, lowest)}
}

func ichimoku(s Series, p []float64) [][]float64 {
	conversion, base := middle(s, int(p[0])), middle(s, int(p[1]))
	spanA := zip(conversion, base, func(a, b float64) float64 { return (a + b) / 2 })
	return [][]float64{conversion, base, spanA, middle(s, int(p[2])), s.Close}
}

// trueRange needs the previous close, so the first bar has none.
func trueRange(s Series) []float64 {
	out := blank(len(s.Close))
	for i := 1; i < len(out); i++ {
		out[i] = max(s.High[i], s.Close[i-1]) - min(s.Low[i], s.Close[i-1])
	}
	return out
}

func atr(s Series, n int) []float64 { return wilder(trueRange(s), n) }

// psar follows Wilder. The first trend is that of the first two closes.
func psar(s Series, p []float64) [][]float64 {
	out := blank(len(s.Close))
	if len(out) < 2 {
		return [][]float64{out}
	}
	step, most := p[0], max(p[0], p[1])
	up := s.Close[1] >= s.Close[0]
	sar, extreme, speed := s.High[0], s.Low[1], step
	if up {
		sar, extreme = s.Low[0], s.High[1]
	}
	for i := 1; i < len(out); i++ {
		if i > 1 {
			sar += speed * (extreme - sar)
		}
		// Never inside the range of the previous two bars.
		for j := max(0, i-2); j < i; j++ {
			if up {
				sar = min(sar, s.Low[j])
			} else {
				sar = max(sar, s.High[j])
			}
		}
		switch {
		case up && s.Low[i] < sar:
			up, sar, extreme, speed = false, max(extreme, s.High[i]), s.Low[i], step
		case !up && s.High[i] > sar:
			up, sar, extreme, speed = true, min(extreme, s.Low[i]), s.High[i], step
		case up && s.High[i] > extreme:
			extreme, speed = s.High[i], min(speed+step, most)
		case !up && s.Low[i] < extreme:
			extreme, speed = s.Low[i], min(speed+step, most)
		}
		out[i] = sar
	}
	return [][]float64{out}
}

func supertrend(s Series, p []float64) [][]float64 {
	up, down := blank(len(s.Close)), blank(len(s.Close))
	rising, started := true, false
	var floor, ceiling float64
	for i, width := range scale(atr(s, int(p[0])), p[1]) {
		if math.IsNaN(width) {
			continue
		}
		mid := (s.High[i] + s.Low[i]) / 2
		low, high := mid-width, mid+width
		if started {
			// A band only tightens while the previous close stayed inside it.
			if s.Close[i-1] >= floor {
				low = max(low, floor)
			}
			if s.Close[i-1] <= ceiling {
				high = min(high, ceiling)
			}
			if rising && s.Close[i] < low {
				rising = false
			} else if !rising && s.Close[i] > high {
				rising = true
			}
		} else {
			started, rising = true, s.Close[i] >= mid
		}
		floor, ceiling = low, high
		if rising {
			up[i] = floor
		} else {
			down[i] = ceiling
		}
	}
	return [][]float64{up, down}
}

// share is part/(part+rest) in percent, unknown when both are zero.
func share(part, rest []float64) []float64 {
	return ratio(part, zip(part, rest, func(a, b float64) float64 { return a + b }), 100)
}

// moves splits the steps of x into rises and falls, both positive.
func moves(x []float64) (rise, fall []float64) {
	rise, fall = blank(len(x)), blank(len(x))
	for i := 1; i < len(x); i++ {
		rise[i], fall[i] = max(x[i]-x[i-1], 0), max(x[i-1]-x[i], 0)
	}
	return rise, fall
}

func rsi(x []float64, n int) []float64 {
	rise, fall := moves(x)
	return share(wilder(rise, n), wilder(fall, n))
}

func macd(s Series, p []float64) [][]float64 {
	sub := func(a, b float64) float64 { return a - b }
	m := zip(ema(s.Close, int(p[0])), ema(s.Close, int(p[1])), sub)
	signal := ema(m, int(p[2]))
	return [][]float64{zip(m, signal, sub), m, signal}
}

// position is where the close stands between the lowest low and the highest high, 0 to 100.
func position(s Series, n int) []float64 {
	low := window(s.Low, n, lowest)
	sub := func(a, b float64) float64 { return a - b }
	return ratio(zip(s.Close, low, sub), zip(window(s.High, n, highest), low, sub), 100)
}

func stochastic(s Series, p []float64) [][]float64 {
	k := sma(position(s, int(p[0])), int(p[1]))
	return [][]float64{k, sma(k, int(p[2]))}
}

func williams(s Series, n int) []float64 {
	out := position(s, n)
	for i := range out {
		out[i] -= 100
	}
	return out
}

func cci(s Series, n int) []float64 {
	return window(typical(s), n, func(w []float64) float64 {
		m, dev := mean(w), 0.0
		for _, v := range w {
			dev += math.Abs(v - m)
		}
		if dev == 0 {
			return nan
		}
		return (w[n-1] - m) / (0.015 * dev / float64(n))
	})
}

func roc(x []float64, n int) []float64 {
	out := blank(len(x))
	for i := n; i < len(x); i++ {
		if x[i-n] != 0 {
			out[i] = (x[i]/x[i-n] - 1) * 100
		}
	}
	return out
}

func adx(s Series, p []float64) [][]float64 {
	n := int(p[0])
	rise, _ := moves(s.High)
	_, fall := moves(s.Low)
	for i := 1; i < len(rise); i++ { // only the larger of the two counts
		switch {
		case rise[i] > fall[i]:
			fall[i] = 0
		case fall[i] > rise[i]:
			rise[i] = 0
		default:
			rise[i], fall[i] = 0, 0
		}
	}
	width := atr(s, n)
	plus, minus := ratio(wilder(rise, n), width, 100), ratio(wilder(fall, n), width, 100)
	dx := zip(plus, minus, func(a, b float64) float64 {
		if a+b == 0 {
			return 0 // moving, but in no direction
		}
		return math.Abs(a-b) / (a + b) * 100
	})
	return [][]float64{wilder(dx, n), plus, minus}
}

func volatility(x []float64, n, perYear int) []float64 {
	r := blank(len(x))
	for i := 1; i < len(x); i++ {
		if x[i] > 0 && x[i-1] > 0 {
			r[i] = math.Log(x[i] / x[i-1])
		}
	}
	return window(r, n, func(w []float64) float64 {
		return math.Sqrt(squares(w)/float64(n-1)*float64(perYear)) * 100
	})
}

func drawdown(x []float64) []float64 {
	out := blank(len(x))
	peak := 0.0
	for i, v := range x {
		if peak = max(peak, v); peak > 0 {
			out[i] = (v/peak - 1) * 100
		}
	}
	return out
}

func obv(s Series) []float64 {
	out := make([]float64, len(s.Close))
	for i := 1; i < len(out); i++ {
		out[i] = out[i-1]
		switch {
		case s.Close[i] > s.Close[i-1]:
			out[i] += s.Volume[i]
		case s.Close[i] < s.Close[i-1]:
			out[i] -= s.Volume[i]
		}
	}
	return out
}

func mfi(s Series, n int) []float64 {
	price := typical(s)
	in, out := moves(price)
	for i := range price {
		flow := price[i] * s.Volume[i]
		if in[i] > 0 {
			in[i] = flow
		}
		if out[i] > 0 {
			out[i] = flow
		}
	}
	return share(sma(in, n), sma(out, n))
}
