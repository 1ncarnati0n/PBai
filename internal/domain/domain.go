// Package domain holds the portfolio vocabulary shared by providers,
// classification and analytics: markets, tracks, asset classes, FX exposure,
// raw snapshots and their data quality.
package domain

import (
	"fmt"
	"time"

	"github.com/shopspring/decimal"
)

type Currency string

const (
	KRW Currency = "KRW"
	USD Currency = "USD"
)

// CashCurrencies are the settlement currencies a snapshot is expected to carry cash for.
var CashCurrencies = [2]Currency{KRW, USD}

// Market is where a security is listed. It comes from the provider's field,
// never from the code's shape: KR codes can mix letters (0101N0).
type Market string

const (
	MarketKR Market = "KR"
	MarketUS Market = "US"
)

type Track string

const (
	KRWTrack       Track = "krw_track"
	USDDirectTrack Track = "usd_direct_track"
)

type AssetClass string

const (
	KREquity          AssetClass = "kr_equity"
	KRListedGlobalETF AssetClass = "kr_listed_global_etf"
	KRWCash           AssetClass = "krw_cash"
	USEquity          AssetClass = "us_equity"
	USETF             AssetClass = "us_etf"
	USDCash           AssetClass = "usd_cash"
)

func (c AssetClass) Track() Track {
	switch c {
	case USEquity, USETF, USDCash:
		return USDDirectTrack
	}
	return KRWTrack
}

type FxExposure string

const (
	KRWPure           FxExposure = "krw_pure"
	KRWHedgedGlobal   FxExposure = "krw_hedged_global"
	KRWUnhedgedGlobal FxExposure = "krw_unhedged_global"
	USDDirect         FxExposure = "usd_direct"
)

// USDExposed is true when the value moves with USD/KRW: unhedged KR-listed
// global ETFs count as dollar exposure even though they trade in won.
func (e FxExposure) USDExposed() bool { return e == KRWUnhedgedGlobal || e == USDDirect }

// Classification is applied when a snapshot is read, never stored in it, so
// changing a rule or override cannot rewrite history.
type Classification struct {
	Track      Track      `json:"track" enum:"krw_track,usd_direct_track"`
	AssetClass AssetClass `json:"assetClass" enum:"kr_equity,kr_listed_global_etf,krw_cash,us_equity,us_etf,usd_cash"`
	FxExposure FxExposure `json:"fxExposure" enum:"krw_pure,krw_hedged_global,krw_unhedged_global,usd_direct"`
}

type FxSource string

const (
	FxFetched        FxSource = "fetched"
	FxConfigFallback FxSource = "config_fallback"
	// FxUnknown marks rows stored before the source was recorded: treated as not fetched.
	FxUnknown FxSource = "unknown"
)

func (s FxSource) labelKo() string {
	switch s {
	case FxFetched:
		return "조회값"
	case FxConfigFallback:
		return "대체값(기본 환율)"
	}
	return "출처 미상(이전 기록)"
}

// Holding is one position as the provider reported it, in its own currency.
type Holding struct {
	Market     Market
	Code       string
	Name       string
	Currency   Currency
	Quantity   decimal.Decimal
	AvgPrice   decimal.Decimal
	LastPrice  decimal.Decimal
	Evaluation decimal.Decimal
	Purchase   decimal.Decimal
	ProfitLoss decimal.Decimal
}

// Cash is one fetched buying-power entry. A failed lookup leaves its entry
// out; a real zero balance is an entry with Amount 0.
type Cash struct {
	Currency Currency
	Amount   decimal.Decimal
}

// Snapshot is an account read at one moment. It is append-only once saved.
type Snapshot struct {
	Source        string // mock or live, set by the provider
	CapturedAt    time.Time
	AccountMasked string
	FxUSDKRW      decimal.Decimal
	FxSource      FxSource
	Holdings      []Holding
	Cash          []Cash
}

type CashState int

const (
	CashKnown CashState = iota
	CashMissing
	CashDuplicate
)

// CashFor reads one currency's cash: missing and duplicate entries both give ok=false.
func (s Snapshot) CashFor(c Currency) (amount decimal.Decimal, state CashState) {
	n := 0
	for _, e := range s.Cash {
		if e.Currency == c {
			n++
			amount = e.Amount
		}
	}
	switch n {
	case 0:
		return decimal.Zero, CashMissing
	case 1:
		return amount, CashKnown
	}
	return decimal.Zero, CashDuplicate
}

// DataQuality says what an analytics result is missing or estimating.
type DataQuality struct {
	Source         string     `json:"source" enum:"mock,live"`
	MissingCash    []Currency `json:"missingCash"`
	DuplicateCash  []Currency `json:"duplicateCash"`
	TotalsComplete bool       `json:"totalsComplete" doc:"False when totals leave missing cash out"`
	FxSource       FxSource   `json:"fxSource" enum:"fetched,config_fallback,unknown"`
	FxEstimated    bool       `json:"fxEstimated"`
	Notices        []string   `json:"notices" doc:"One Korean line per problem, shared by screens and agent prompts"`
}

// QualityOf builds the quality of s, given the source of the rate actually used.
func QualityOf(s Snapshot, fx FxSource) DataQuality {
	q := DataQuality{Source: s.Source, MissingCash: []Currency{}, DuplicateCash: []Currency{}, FxSource: fx, FxEstimated: fx != FxFetched}
	for _, c := range CashCurrencies {
		switch _, st := s.CashFor(c); st {
		case CashMissing:
			q.MissingCash = append(q.MissingCash, c)
		case CashDuplicate:
			q.DuplicateCash = append(q.DuplicateCash, c)
		}
	}
	q.TotalsComplete = q.CashComplete()
	q.Notices = q.notices()
	return q
}

func (q DataQuality) CashComplete() bool { return len(q.MissingCash) == 0 && len(q.DuplicateCash) == 0 }

// IsComplete: usable for comparisons, plans and saved strategies.
func (q DataQuality) IsComplete() bool { return q.CashComplete() && !q.FxEstimated }

func (q DataQuality) notices() []string {
	out := []string{}
	for _, c := range q.MissingCash {
		out = append(out, fmt.Sprintf("%s 매수 가능 금액 조회 실패: 빠짐 (0원이 아님). 총액·비중은 이 현금을 뺀 불완전 값", c))
	}
	for _, c := range q.DuplicateCash {
		out = append(out, fmt.Sprintf("%s 매수 가능 금액 중복 항목: 빠짐으로 처리. 총액·비중은 이 현금을 뺀 불완전 값", c))
	}
	if q.FxEstimated {
		out = append(out, fmt.Sprintf("USD/KRW 환율이 %s입니다: 달러 자산의 원화 환산·비중은 추정 값", q.FxSource.labelKo()))
	}
	return out
}
