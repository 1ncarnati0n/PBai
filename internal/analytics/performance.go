package analytics

import (
	"math"

	"github.com/shopspring/decimal"
)

// minReturns is how many daily returns a yearly volatility needs: fewer say
// little about a year.
const minReturns = 20

// Close is one finished trading day's closing price.
type Close struct {
	Date  string
	Price decimal.Decimal
}

// Performance is what a price did between two closes, in its own currency.
type Performance struct {
	ReturnPct      decimal.Decimal  `json:"returnPct" doc:"Last close over the first, less one, in percent. Price only: dividends are not added"`
	MaxDrawdownPct decimal.Decimal  `json:"maxDrawdownPct" doc:"Largest fall from an earlier close within the period; 0 when it never fell"`
	PeakDate       string           `json:"peakDate" doc:"Where that fall began; empty when it never fell"`
	TroughDate     string           `json:"troughDate" doc:"Where it ended; empty when it never fell"`
	VolatilityPct  *decimal.Decimal `json:"volatilityPct" nullable:"true" doc:"Sample standard deviation of daily log returns, over 252 days a year, as the hv indicator; null under 20 returns"`
	Days           int              `json:"days" doc:"Trading days after the first close"`
}

// PerformanceOf measures closes, oldest first. It needs at least one.
func PerformanceOf(closes []Close) Performance {
	first, last := closes[0], closes[len(closes)-1]
	p := Performance{ReturnPct: ChangePct(first.Price, last.Price), Days: len(closes) - 1}
	peak := first
	for _, c := range closes {
		if c.Price.GreaterThan(peak.Price) {
			peak = c
		}
		if fall := ChangePct(peak.Price, c.Price); fall.LessThan(p.MaxDrawdownPct) {
			p.MaxDrawdownPct, p.PeakDate, p.TroughDate = fall, peak.Date, c.Date
		}
	}
	if p.Days >= minReturns {
		v := decimal.NewFromFloat(volatility(closes)).Round(4)
		p.VolatilityPct = &v
	}
	return p
}

// ChangePct is how far to is from from, in percent.
func ChangePct(from, to decimal.Decimal) decimal.Decimal {
	return to.Sub(from).Mul(decimal.NewFromInt(100)).DivRound(from, 4)
}

func volatility(closes []Close) float64 {
	n := len(closes) - 1
	returns, mean := make([]float64, n), 0.0
	for i := range returns {
		returns[i] = math.Log(closes[i+1].Price.InexactFloat64() / closes[i].Price.InexactFloat64())
		mean += returns[i] / float64(n)
	}
	sum := 0.0
	for _, r := range returns {
		sum += (r - mean) * (r - mean)
	}
	return math.Sqrt(sum/float64(n-1)*252) * 100
}
