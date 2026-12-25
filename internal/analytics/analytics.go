// Package analytics turns raw snapshots into two-track analytics, exposures,
// groups by underlying, concentration checks and changes between snapshots.
// The two-track part started from legacy-rust pbai-core/src/analytics.rs; targets,
// drift and the split of a contribution follow docs/roadmap.md instead.
package analytics

import (
	"slices"
	"time"

	"github.com/shopspring/decimal"

	"github.com/1ncarnati0n/PBai_backEnd/internal/classify"
	"github.com/1ncarnati0n/PBai_backEnd/internal/domain"
)

// Version identifies the formulas below. Raise it when a change alters any result.
const Version = "1"

// fallbackFx replaces a non-positive rate; the result is marked estimated.
var fallbackFx = decimal.NewFromInt(1400)

// Money and percentages travel as decimal strings; *Decimal is null when unknown.
type Analytics struct {
	Source             string             `json:"source" enum:"mock,live"`
	AsOf               time.Time          `json:"asOf"`
	AccountMasked      string             `json:"accountMasked"`
	Quality            domain.DataQuality `json:"quality"`
	FxUSDKRW           decimal.Decimal    `json:"fxUsdKrw" doc:"Rate actually used; see quality.fxSource"`
	TotalKRW           decimal.Decimal    `json:"totalKrw" doc:"Partial sum when quality.totalsComplete is false"`
	TotalUSDEquivalent decimal.Decimal    `json:"totalUsdEquivalent"`
	TotalCashKRW       *decimal.Decimal   `json:"totalCashKrw" nullable:"true"`
	TotalCashPct       *decimal.Decimal   `json:"totalCashPct" nullable:"true"`
	ProfitLossKRW      decimal.Decimal    `json:"profitLossKrw"`
	ProfitLossRatePct  decimal.Decimal    `json:"profitLossRatePct"`
	// Null when any holding lacks the figure: a partial sum would read as the whole.
	DailyProfitLossKRW     *decimal.Decimal `json:"dailyProfitLossKrw" nullable:"true" doc:"The latest trading day's profit, dollars at today's rate"`
	DailyProfitLossRatePct *decimal.Decimal `json:"dailyProfitLossRatePct" nullable:"true"`
	ProfitLossAfterCostKRW *decimal.Decimal `json:"profitLossAfterCostKrw" nullable:"true" doc:"Profit left after the commission and tax of selling everything now"`
	TrackA                 TrackMetric      `json:"trackA"`
	TrackB                 TrackMetric      `json:"trackB"`
	Geography              Geography        `json:"geography"`
	CurrencyExposure       CurrencyExposure `json:"currencyExposure"`
	MarketExposure         MarketExposure   `json:"marketExposure"`
	Holdings               []HoldingMetric  `json:"holdings" doc:"Largest KRW value first"`
}

type TrackMetric struct {
	Track              domain.Track       `json:"track" enum:"krw_track,usd_direct_track"`
	TotalKRW           decimal.Decimal    `json:"totalKrw"`
	TotalUSD           *decimal.Decimal   `json:"totalUsd" nullable:"true" doc:"Track B only"`
	InvestedKRW        decimal.Decimal    `json:"investedKrw"`
	CashKRW            *decimal.Decimal   `json:"cashKrw" nullable:"true"`
	ProfitLossKRW      decimal.Decimal    `json:"profitLossKrw"`
	ProfitLossUSD      *decimal.Decimal   `json:"profitLossUsd" nullable:"true" doc:"Track B only"`
	ProfitLossRatePct  decimal.Decimal    `json:"profitLossRatePct"`
	PortfolioWeightPct decimal.Decimal    `json:"portfolioWeightPct"`
	AssetClasses       []AssetClassMetric `json:"assetClasses"`
}

type AssetClassMetric struct {
	AssetClass         domain.AssetClass `json:"assetClass" enum:"kr_equity,kr_listed_global_etf,krw_cash,us_equity,us_etf,usd_cash"`
	ValueKRW           *decimal.Decimal  `json:"valueKrw" nullable:"true" doc:"Null for a cash class whose balance is missing"`
	TrackWeightPct     *decimal.Decimal  `json:"trackWeightPct" nullable:"true"`
	PortfolioWeightPct *decimal.Decimal  `json:"portfolioWeightPct" nullable:"true"`
}

type Geography struct {
	KRUnderlyingPct     decimal.Decimal  `json:"krUnderlyingPct"`
	GlobalUnderlyingPct decimal.Decimal  `json:"globalUnderlyingPct"`
	CashPct             *decimal.Decimal `json:"cashPct" nullable:"true"`
}

type CurrencyExposure struct {
	KRWEffectivePct decimal.Decimal `json:"krwEffectivePct"`
	USDEffectivePct decimal.Decimal `json:"usdEffectivePct" doc:"Unhedged KR-listed global ETFs count as USD"`
}

// MarketExposure counts a leveraged fund by its factor: how far the portfolio
// moves in a day when every underlying moves 1%. Factors hold for one day; over
// longer periods daily resetting makes the return differ from the multiple.
//
// Currency exposure is not multiplied: a dollar fund's won value moves 1% with
// a 1% change of the rate, whatever its leverage.
type MarketExposure struct {
	InvestedPct decimal.Decimal  `json:"investedPct" doc:"Holdings without cash, each counted once, as a share of total assets"`
	GrossPct    *decimal.Decimal `json:"grossPct" nullable:"true" doc:"Sum of |factor| x value as a share of total assets; null when a factor is unknown"`
	NetPct      *decimal.Decimal `json:"netPct" nullable:"true" doc:"As grossPct, with inverse funds subtracted"`
	Leveraged   int              `json:"leveraged" doc:"Holdings whose factor is not 1"`
	Unknown     []string         `json:"unknown" doc:"Names of the holdings whose factor is unknown"`
}

func marketExposure(s domain.Snapshot, fx, total decimal.Decimal) MarketExposure {
	m := MarketExposure{Unknown: []string{}}
	var invested, gross, net decimal.Decimal
	for _, h := range s.Holdings {
		eval := toKRW(h.Evaluation, h.Currency, fx)
		invested = invested.Add(eval)
		if h.Leverage == nil {
			m.Unknown = append(m.Unknown, h.Name)
			continue
		}
		if !h.Leverage.Equal(decimal.NewFromInt(1)) {
			m.Leveraged++
		}
		net = net.Add(eval.Mul(*h.Leverage))
		gross = gross.Add(eval.Mul(h.Leverage.Abs()))
	}
	m.InvestedPct = pct(invested, total)
	if len(m.Unknown) == 0 {
		m.GrossPct, m.NetPct = ptr(pct(gross, total)), ptr(pct(net, total))
	}
	return m
}

type HoldingMetric struct {
	Market   domain.Market   `json:"market" enum:"KR,US"`
	Code     string          `json:"code"`
	Name     string          `json:"name"`
	Currency domain.Currency `json:"currency" enum:"KRW,USD"`
	domain.Classification
	Quantity               decimal.Decimal  `json:"quantity"`
	AvgPrice               decimal.Decimal  `json:"avgPrice"`
	LastPrice              decimal.Decimal  `json:"lastPrice"`
	EvaluationNative       decimal.Decimal  `json:"evaluationNative"`
	EvaluationKRW          decimal.Decimal  `json:"evaluationKrw"`
	ProfitLossNative       decimal.Decimal  `json:"profitLossNative"`
	ProfitLossKRW          decimal.Decimal  `json:"profitLossKrw"`
	ProfitLossRatePct      decimal.Decimal  `json:"profitLossRatePct"`
	DailyProfitLossKRW     *decimal.Decimal `json:"dailyProfitLossKrw" nullable:"true"`
	DailyProfitLossRatePct *decimal.Decimal `json:"dailyProfitLossRatePct" nullable:"true"`
	PortfolioWeightPct     decimal.Decimal  `json:"portfolioWeightPct"`
	TrackWeightPct         decimal.Decimal  `json:"trackWeightPct"`
	Leverage               *decimal.Decimal `json:"leverage" nullable:"true" doc:"Times its underlying it moves in a day; negative for inverse; null when unknown"`
	ExposurePct            *decimal.Decimal `json:"exposurePct" nullable:"true" doc:"leverage x value as a share of total assets"`
}

// Compute classifies each holding at read time and builds the analytics.
// Rounding happens at the same points as the Rust original.
func Compute(s domain.Snapshot, o classify.Overrides) Analytics {
	fx, fxSource := s.Fx()
	if !fx.IsPositive() {
		fx, fxSource = fallbackFx, domain.FxConfigFallback
	}
	q := domain.QualityOf(s, fxSource)

	krwCash := cashOf(s, domain.KRW)
	usdCash := cashOf(s, domain.USD)
	usdCashKRW := mapOpt(usdCash, func(v decimal.Decimal) decimal.Decimal { return round2(v.Mul(fx)) })

	var aInv, aPurch, aPL, bInvUSD, bPurchUSD, bPLUSD, krUnder, globalUnder decimal.Decimal
	krwEff, usdEff := known(krwCash), known(usdCashKRW)
	classTotals := map[domain.AssetClass]decimal.Decimal{}
	classes := make([]domain.Classification, len(s.Holdings))
	for i, h := range s.Holdings {
		c := classify.Classify(h, o)
		classes[i] = c
		eval := toKRW(h.Evaluation, h.Currency, fx)
		if c.Track == domain.KRWTrack {
			aInv, aPurch, aPL = aInv.Add(eval), aPurch.Add(toKRW(h.Purchase, h.Currency, fx)), aPL.Add(toKRW(h.ProfitLoss, h.Currency, fx))
		} else {
			bInvUSD, bPurchUSD, bPLUSD = bInvUSD.Add(h.Evaluation), bPurchUSD.Add(h.Purchase), bPLUSD.Add(h.ProfitLoss)
		}
		classTotals[c.AssetClass] = classTotals[c.AssetClass].Add(eval)
		switch c.AssetClass {
		case domain.KREquity:
			krUnder = krUnder.Add(eval)
		case domain.KRListedGlobalETF, domain.USEquity, domain.USETF:
			globalUnder = globalUnder.Add(eval)
		}
		if c.FxExposure.USDExposed() {
			usdEff = usdEff.Add(eval)
		} else {
			krwEff = krwEff.Add(eval)
		}
	}

	aTotal := round2(aInv.Add(known(krwCash)))
	bTotalUSD := round2(bInvUSD.Add(known(usdCash)))
	bTotal := round2(bTotalUSD.Mul(fx))
	bPLKRW := round2(bPLUSD.Mul(fx))
	total := round2(aTotal.Add(bTotal))

	var totalCash *decimal.Decimal
	if krwCash != nil && usdCashKRW != nil {
		v := round2(krwCash.Add(*usdCashKRW))
		totalCash = &v
	}
	totalCashPct := mapOpt(totalCash, func(v decimal.Decimal) decimal.Decimal { return pct(v, total) })
	plKRW := round2(aPL.Add(bPLKRW))

	classMetric := func(c domain.AssetClass, trackTotal decimal.Decimal) AssetClassMetric {
		var v *decimal.Decimal
		switch c {
		case domain.KRWCash:
			v = mapOpt(krwCash, round2)
		case domain.USDCash:
			v = usdCashKRW
		default: // a class with no holdings is a real zero
			x := round2(classTotals[c])
			v = &x
		}
		return AssetClassMetric{
			AssetClass:         c,
			ValueKRW:           v,
			TrackWeightPct:     mapOpt(v, func(x decimal.Decimal) decimal.Decimal { return pct(x, trackTotal) }),
			PortfolioWeightPct: mapOpt(v, func(x decimal.Decimal) decimal.Decimal { return pct(x, total) }),
		}
	}

	a := Analytics{
		Source: s.Source, AsOf: s.CapturedAt, AccountMasked: s.AccountMasked,
		Quality:  q,
		FxUSDKRW: fx, TotalKRW: total, TotalUSDEquivalent: safeDiv(total, fx),
		TotalCashKRW: totalCash, TotalCashPct: totalCashPct,
		ProfitLossKRW: plKRW, ProfitLossRatePct: pct(plKRW, aPurch.Add(round2(bPurchUSD.Mul(fx)))),
		TrackA: TrackMetric{
			Track: domain.KRWTrack, TotalKRW: aTotal, InvestedKRW: round2(aInv),
			CashKRW: mapOpt(krwCash, round2), ProfitLossKRW: round2(aPL), ProfitLossRatePct: pct(aPL, aPurch),
			PortfolioWeightPct: pct(aTotal, total),
			AssetClasses:       []AssetClassMetric{classMetric(domain.KREquity, aTotal), classMetric(domain.KRListedGlobalETF, aTotal), classMetric(domain.KRWCash, aTotal)},
		},
		TrackB: TrackMetric{
			Track: domain.USDDirectTrack, TotalKRW: bTotal, TotalUSD: &bTotalUSD, InvestedKRW: round2(bInvUSD.Mul(fx)),
			CashKRW: usdCashKRW, ProfitLossKRW: bPLKRW, ProfitLossUSD: ptr(round2(bPLUSD)), ProfitLossRatePct: pct(bPLUSD, bPurchUSD),
			PortfolioWeightPct: pct(bTotal, total),
			AssetClasses:       []AssetClassMetric{classMetric(domain.USEquity, bTotal), classMetric(domain.USETF, bTotal), classMetric(domain.USDCash, bTotal)},
		},
		Geography:        Geography{KRUnderlyingPct: pct(krUnder, total), GlobalUnderlyingPct: pct(globalUnder, total), CashPct: totalCashPct},
		CurrencyExposure: CurrencyExposure{KRWEffectivePct: pct(krwEff, total), USDEffectivePct: pct(usdEff, total)},
		MarketExposure:   marketExposure(s, fx, total),
		Holdings:         make([]HoldingMetric, len(s.Holdings)),
	}
	sumKRW := func(of func(domain.Holding) *decimal.Decimal) *decimal.Decimal {
		sum := decimal.Zero
		for _, h := range s.Holdings {
			v := of(h)
			if v == nil {
				return nil
			}
			sum = sum.Add(toKRW(*v, h.Currency, fx))
		}
		return ptr(round2(sum))
	}
	a.ProfitLossAfterCostKRW = sumKRW(func(h domain.Holding) *decimal.Decimal { return h.ProfitLossAfterCost })
	a.DailyProfitLossKRW = sumKRW(func(h domain.Holding) *decimal.Decimal { return h.DailyProfitLoss })
	a.DailyProfitLossRatePct = mapOpt(a.DailyProfitLossKRW, func(v decimal.Decimal) decimal.Decimal {
		return pct(v, aInv.Add(bInvUSD.Mul(fx)).Sub(v))
	})
	for i, h := range s.Holdings {
		evalKRW := round2(toKRW(h.Evaluation, h.Currency, fx))
		trackTotal := aTotal
		if classes[i].Track == domain.USDDirectTrack {
			trackTotal = bTotal
		}
		a.Holdings[i] = HoldingMetric{
			Market: h.Market, Code: h.Code, Name: h.Name, Currency: h.Currency, Classification: classes[i],
			Quantity: h.Quantity, AvgPrice: round2(h.AvgPrice), LastPrice: round2(h.LastPrice),
			EvaluationNative: round2(h.Evaluation), EvaluationKRW: evalKRW,
			ProfitLossNative: round2(h.ProfitLoss), ProfitLossKRW: round2(toKRW(h.ProfitLoss, h.Currency, fx)),
			ProfitLossRatePct:      pct(h.ProfitLoss, h.Purchase),
			DailyProfitLossKRW:     mapOpt(h.DailyProfitLoss, func(v decimal.Decimal) decimal.Decimal { return round2(toKRW(v, h.Currency, fx)) }),
			DailyProfitLossRatePct: mapOpt(h.DailyProfitLoss, func(v decimal.Decimal) decimal.Decimal { return pct(v, h.Evaluation.Sub(v)) }),
			PortfolioWeightPct:     pct(evalKRW, total), TrackWeightPct: pct(evalKRW, trackTotal),
			Leverage:    h.Leverage,
			ExposurePct: mapOpt(h.Leverage, func(f decimal.Decimal) decimal.Decimal { return pct(toKRW(h.Evaluation, h.Currency, fx).Mul(f), total) }),
		}
	}
	slices.SortStableFunc(a.Holdings, func(x, y HoldingMetric) int { return y.EvaluationKRW.Cmp(x.EvaluationKRW) })
	return a
}

func cashOf(s domain.Snapshot, c domain.Currency) *decimal.Decimal {
	if v, st := s.CashFor(c); st == domain.CashKnown {
		return &v
	}
	return nil
}

func toKRW(v decimal.Decimal, c domain.Currency, fx decimal.Decimal) decimal.Decimal {
	if c == domain.USD {
		return v.Mul(fx)
	}
	return v
}

// round2 matches rust_decimal round_dp(2): banker's rounding.
func round2(v decimal.Decimal) decimal.Decimal { return v.RoundBank(2) }

// pct is 0 for a non-positive denominator, as in the Rust original.
func pct(num, den decimal.Decimal) decimal.Decimal {
	if !den.IsPositive() {
		return decimal.Zero
	}
	return round2(num.Mul(decimal.NewFromInt(100)).Div(den))
}

func safeDiv(num, den decimal.Decimal) decimal.Decimal {
	if !den.IsPositive() {
		return decimal.Zero
	}
	return round2(num.Div(den))
}

// known is a missing amount's share of a partial sum (0). Use only where the
// result is marked partial by quality.totalsComplete; never display it.
func known(v *decimal.Decimal) decimal.Decimal {
	if v == nil {
		return decimal.Zero
	}
	return *v
}

func mapOpt(v *decimal.Decimal, f func(decimal.Decimal) decimal.Decimal) *decimal.Decimal {
	if v == nil {
		return nil
	}
	return ptr(f(*v))
}

func ptr(v decimal.Decimal) *decimal.Decimal { return &v }
