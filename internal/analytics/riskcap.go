package analytics

import (
	"github.com/shopspring/decimal"

	"github.com/1ncarnati0n/PBai_backEnd/internal/domain"
)

// RiskCap is the largest share of financial assets that may sit in risky ones.
// It is a plain calculation from the user's principles, not a forecast.
type RiskCap struct {
	AssetsKRW    decimal.Decimal  `json:"assetsKrw" doc:"All financial assets: the brokerage accounts plus the outside accounts"`
	FloorKRW     decimal.Decimal  `json:"floorKrw" doc:"Emergency fund plus near-term goals, kept in safe assets"`
	EmergencyKRW decimal.Decimal  `json:"emergencyKrw"`
	CapacityPct  decimal.Decimal  `json:"capacityPct" doc:"What is left above the floor"`
	TolerancePct *decimal.Decimal `json:"tolerancePct" nullable:"true" doc:"The share whose crash loss equals maxLossKrw; null without maxLossKrw"`
	CapPct       decimal.Decimal  `json:"capPct" doc:"The smaller of the two, never above 100; rounded down"`
	CapKRW       decimal.Decimal  `json:"capKrw"`
	CrashLossKRW decimal.Decimal  `json:"crashLossKrw" doc:"Loss if assets at the cap fall by crashPct"`
	RiskyKRW     decimal.Decimal  `json:"riskyKrw" doc:"Risky assets now; every listed holding counts, bond funds included"`
	RiskyPct     decimal.Decimal  `json:"riskyPct"`
	Over         bool             `json:"over" doc:"riskyPct is above capPct"`
}

var hundred = decimal.NewFromInt(100)

// ComputeRiskCap needs p's living costs and near-term goals set, and assets above zero.
func ComputeRiskCap(p domain.Principles, assets, risky decimal.Decimal) RiskCap {
	emergency := p.MonthlyEssentialKRW.Mul(decimal.NewFromInt(int64(p.EmergencyMonths)))
	c := RiskCap{AssetsKRW: assets, RiskyKRW: risky, EmergencyKRW: emergency, FloorKRW: emergency.Add(*p.NearTermGoalsKRW)}

	room := decimal.Max(decimal.Zero, assets.Sub(c.FloorKRW))
	c.CapacityPct = floorPct(room, assets)
	c.CapPct = c.CapacityPct
	if p.MaxLossKRW != nil {
		// loss / (assets x crash%) as a percent
		t := decimal.Min(hundred, floorPct(p.MaxLossKRW.Mul(hundred), assets.Mul(p.CrashPct)))
		c.TolerancePct = &t
		c.CapPct = decimal.Min(c.CapPct, t)
	}
	c.CapKRW = assets.Mul(c.CapPct).Div(hundred).Floor()
	c.CrashLossKRW = c.CapKRW.Mul(p.CrashPct).Div(hundred).Floor()
	c.RiskyPct = pct(risky, assets)
	c.Over = risky.GreaterThan(assets.Mul(c.CapPct).Div(hundred))
	return c
}

// floorPct rounds down, so a cap is never shown above what was calculated.
func floorPct(num, den decimal.Decimal) decimal.Decimal {
	return num.Mul(hundred).Div(den).Truncate(2)
}
