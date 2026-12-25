package analytics

import (
	"math"
	"time"

	"github.com/shopspring/decimal"
)

// Valued is an account's total at one moment.
type Valued struct {
	At   time.Time
	Date string // Korean day
	KRW  decimal.Decimal
}

// Risk measures an index of the account that money put in or taken out does not move.
type Risk struct {
	DrawdownPct    decimal.Decimal  `json:"drawdownPct" doc:"Now against the highest point on record; 0 at the top, negative below it"`
	PeakDate       string           `json:"peakDate" doc:"Day of that highest point"`
	MaxDrawdownPct decimal.Decimal  `json:"maxDrawdownPct" doc:"Deepest fall on record. Not a limit on what may come"`
	MaxPeakDate    string           `json:"maxPeakDate" doc:"Empty when it never fell"`
	MaxTroughDate  string           `json:"maxTroughDate" doc:"Empty when it never fell"`
	VolatilityPct  *decimal.Decimal `json:"volatilityPct" nullable:"true" doc:"Per year, over the last 90 days; null under 20 records in them"`
}

const volatilityDays = 90

// ComputeRisk needs points and flows oldest first. A flow counts between the
// two points it falls in, as if it came just before the later one. False with
// fewer than two points, or when the flows do not fit the totals.
func ComputeRisk(points []Valued, flows []Flow) (Risk, bool) {
	if len(points) < 2 {
		return Risk{}, false
	}
	index := []Close{{points[0].Date, hundred}}
	next := 0
	for next < len(flows) && !flows[next].At.After(points[0].At) {
		next++
	}
	for i := 1; i < len(points); i++ {
		kept := points[i].KRW
		for ; next < len(flows) && !flows[next].At.After(points[i].At); next++ {
			kept = kept.Sub(flows[next].KRW)
		}
		if !points[i-1].KRW.IsPositive() || !kept.IsPositive() {
			return Risk{}, false
		}
		index = append(index, Close{points[i].Date, index[i-1].Price.Mul(kept).DivRound(points[i-1].KRW, 12)})
	}
	p := PerformanceOf(index)
	r := Risk{MaxDrawdownPct: p.MaxDrawdownPct.Round(2), MaxPeakDate: p.PeakDate, MaxTroughDate: p.TroughDate}
	peak := index[0]
	for _, c := range index {
		if c.Price.GreaterThanOrEqual(peak.Price) {
			peak = c
		}
	}
	r.PeakDate, r.DrawdownPct = peak.Date, ChangePct(peak.Price, index[len(index)-1].Price).Round(2)

	// Records come on weekends too and some days are missing, so the squares
	// are spread over the time that passed, not over a number of returns.
	from := len(points) - 1
	for from > 0 && points[len(points)-1].At.Sub(points[from-1].At) <= volatilityDays*24*time.Hour {
		from--
	}
	if n := len(points) - 1 - from; n >= minReturns {
		sum := 0.0
		for i := from + 1; i < len(index); i++ {
			x := math.Log(index[i].Price.InexactFloat64() / index[i-1].Price.InexactFloat64())
			sum += x * x
		}
		days := points[len(points)-1].At.Sub(points[from].At).Hours() / 24
		r.VolatilityPct = ptr(decimal.NewFromFloat(math.Sqrt(sum/days*365) * 100).Round(2))
	}
	return r, true
}
