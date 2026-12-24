package indicator

import (
	"math"
	"testing"
)

// wave is a repeatable series with trends and turns.
func wave(n int) Series {
	s := Series{High: make([]float64, n), Low: make([]float64, n), Close: make([]float64, n), Volume: make([]float64, n)}
	for i := range n {
		x := float64(i)
		s.Close[i] = math.Round(10000 + 8*x + 900*math.Sin(x/9) + 350*math.Sin(x*1.7))
		s.High[i] = s.Close[i] + 40 + math.Round(60*math.Abs(math.Sin(x*2.3)))
		s.Low[i] = s.Close[i] - 40 - math.Round(60*math.Abs(math.Cos(x*3.1)))
		s.Volume[i] = 1000 + math.Round(500*math.Abs(math.Sin(x*0.9)))
	}
	return s
}

func compute(t *testing.T, text string, s Series) []Line {
	t.Helper()
	r, err := Parse(text)
	if err != nil {
		t.Fatal(err)
	}
	return r.Compute(s, 252)
}

// The last values as TA-Lib gives them (github.com/markcheno/go-talib
// 4ff5e103edd9) for wave(600), long after the different starts have faded.
func TestAgainstTALib(t *testing.T) {
	for _, c := range []struct {
		key  string
		want []string
	}{
		{"sma:20", []string{"15046.7000"}},
		{"ema:20", []string{"14830.3323"}},
		{"wma:20", []string{"14818.1000"}},
		{"bb:20:2", []string{"16022.7826", "15046.7000", "14070.6174"}},
		{"rsi:14", []string{"45.4309"}},
		{"macd:12:26:9", []string{"-131.4197", "-150.0388", "-18.6191"}},
		{"stoch:14:3:3", []string{"14.4865", "17.7535"}},
		{"cci:20", []string{"-96.4190"}},
		{"willr:14", []string{"-68.6398"}},
		{"roc:12", []string{"-3.6881"}},
		{"adx:14", []string{"9.9948", "36.7075", "42.9323"}},
		{"atr:14", []string{"442.0133"}},
		{"mfi:14", []string{"39.8237"}},
		{"psar:0.02:0.2", []string{"14944.3208"}},
		{"obv", []string{"12746.0000"}}, // TA-Lib starts from the first volume, here from 0
	} {
		for i, l := range compute(t, c.key, wave(600)) {
			if got := l.Values[599]; got == nil || got.StringFixed(4) != c.want[i] {
				t.Errorf("%s line %d = %v, want %s", c.key, i, got, c.want[i])
			}
		}
	}
}

func TestSmallSeriesByHand(t *testing.T) {
	s := Series{
		High:   []float64{11, 13, 12, 16},
		Low:    []float64{9, 10, 8, 12},
		Close:  []float64{10, 12, 9, 15},
		Volume: []float64{1, 3, 0, 2},
	}
	for _, c := range []struct {
		key  string
		line int
		want []string // "" is unknown
	}{
		{"vwma:2", 0, []string{"", "11.5", "12", "15"}},             // (10+36)/4, 36/3, 30/2
		{"envelope:2:10", 0, []string{"", "12.1", "11.55", "13.2"}}, // means 11, 10.5, 12
		{"donchian:2", 0, []string{"", "13", "13", "16"}},
		{"donchian:2", 1, []string{"", "11", "10.5", "12"}},
		{"donchian:2", 2, []string{"", "9", "8", "8"}},
		{"atr:2", 0, []string{"", "", "3.5", "5.25"}},                // ranges 3, 4, 7
		{"keltner:2:2:1", 0, []string{"", "", "13.1667", "18.4722"}}, // EMA 11, 9.6667, 13.2222
		{"disparity:2", 0, []string{"", "109.0909", "85.7143", "125"}},
		{"drawdown", 0, []string{"0", "0", "-25", "0"}},
		{"obv", 0, []string{"0", "3", "3", "5"}},
		{"volsma:2", 0, []string{"", "2", "1.5", "1"}},
		{"ichimoku:2:3:4", 0, []string{"", "11", "10.5", "12"}},
		{"ichimoku:2:3:4", 1, []string{"", "", "10.5", "12"}},
		{"ichimoku:2:3:4", 3, []string{"", "", "", "12"}},
	} {
		got := compute(t, c.key, s)[c.line].Values
		for i, w := range c.want {
			if (got[i] == nil) != (w == "") || (got[i] != nil && got[i].String() != w) {
				t.Errorf("%s line %d [%d] = %v, want %q", c.key, c.line, i, got[i], w)
			}
		}
	}
}

func TestSupertrendSwitchesSides(t *testing.T) {
	s := wave(300)
	got := compute(t, "supertrend:10:3", s)
	switches, was := 0, 0
	for i := 10; i < 300; i++ {
		up, down := got[0].Values[i], got[1].Values[i]
		if (up == nil) == (down == nil) {
			t.Fatalf("bar %d: up %v, down %v", i, up, down)
		}
		side := 1
		if up != nil && up.InexactFloat64() > s.Close[i] {
			t.Errorf("bar %d: rising line %v above the close %v", i, up, s.Close[i])
		}
		if down != nil {
			side = -1
			if down.InexactFloat64() < s.Close[i] {
				t.Errorf("bar %d: falling line %v under the close %v", i, down, s.Close[i])
			}
		}
		if was != 0 && side != was {
			switches++
		}
		was = side
	}
	if switches < 4 {
		t.Errorf("%d switches", switches)
	}
}

// Whatever the series, a line is as long as it, and no value is made up where
// there is nothing to divide by.
func TestEveryIndicatorOnPoorSeries(t *testing.T) {
	still := Series{}
	for range 80 { // 0.1 does not add up exactly in binary
		still.High, still.Low, still.Close, still.Volume = append(still.High, 0.1), append(still.Low, 0.1), append(still.Close, 0.1), append(still.Volume, 0)
	}
	unknown := map[string]bool{"rsi": true, "stoch": true, "cci": true, "willr": true, "bbp": true, "mfi": true, "vwma": true, "adx": true}
	seen := map[string]bool{}
	for _, d := range Catalog() {
		if seen[d.ID] {
			t.Errorf("%s is listed twice", d.ID)
		}
		seen[d.ID] = true
		for _, s := range []Series{{}, wave(1), wave(2), wave(400), still} {
			lines := compute(t, d.ID, s)
			if len(lines) != len(d.Lines) {
				t.Fatalf("%s: %d lines for %d definitions", d.ID, len(lines), len(d.Lines))
			}
			for i, l := range lines {
				if len(l.Values) != len(s.Close) {
					t.Fatalf("%s line %d: %d values for %d bars", d.ID, i, len(l.Values), len(s.Close))
				}
			}
		}
		if last := compute(t, d.ID, still)[0].Values[79]; (last == nil) != unknown[d.ID] && d.ID != "supertrend" {
			t.Errorf("%s of a still series = %v", d.ID, last)
		}
	}
}

func TestVolatilityIsAnnualised(t *testing.T) {
	r, _ := Parse("hv:2")
	s := Series{Close: []float64{100, 110, 100}} // log returns +r, -r: sample deviation r*sqrt(2)
	want := math.Log(1.1) * math.Sqrt2 * math.Sqrt(52) * 100
	if got := r.Compute(s, 52)[0].Values[2]; got == nil || math.Abs(got.InexactFloat64()-want) > 1e-4 {
		t.Errorf("hv = %v, want %.4f", got, want)
	}
}
