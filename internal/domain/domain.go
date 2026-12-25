// Package domain holds the portfolio vocabulary shared by providers,
// classification and analytics: markets, tracks, asset classes, FX exposure,
// raw snapshots and their data quality.
package domain

import (
	"errors"
	"fmt"
	"time"

	"github.com/shopspring/decimal"
)

// ErrNotFound: the requested record is not stored.
var ErrNotFound = errors.New("저장된 자료를 찾을 수 없습니다")

// ErrConflict: the record changed since the caller read it.
var ErrConflict = errors.New("다른 곳에서 먼저 저장했습니다. 다시 읽은 뒤 고치세요")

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

// AssignedClassification is a classification the user gave one security, either
// saved (manual) or for a single request (assumption).
type AssignedClassification struct {
	Market     Market     `json:"market" enum:"KR,US"`
	Code       string     `json:"code"`
	AssetClass AssetClass `json:"assetClass" enum:"kr_equity,kr_listed_global_etf,us_equity,us_etf"`
	FxExposure FxExposure `json:"fxExposure" enum:"krw_pure,krw_hedged_global,krw_unhedged_global,usd_direct"`
}

// Check rejects a class of the other market (its won amounts would be converted
// as dollars), a cash class, and an exposure that contradicts the class.
func (a AssignedClassification) Check() error {
	ok := false
	switch a.AssetClass {
	case KREquity:
		ok = a.Market == MarketKR && a.FxExposure == KRWPure
	case KRListedGlobalETF:
		ok = a.Market == MarketKR && (a.FxExposure == KRWHedgedGlobal || a.FxExposure == KRWUnhedgedGlobal)
	case USEquity, USETF:
		ok = a.Market == MarketUS && a.FxExposure == USDDirect
	}
	if !ok {
		return fmt.Errorf("%s 종목 %s에 자산군 %s · 환노출 %s를 지정할 수 없습니다", a.Market, a.Code, a.AssetClass, a.FxExposure)
	}
	return nil
}

func (a AssignedClassification) Classification() Classification {
	return Classification{Track: a.AssetClass.Track(), AssetClass: a.AssetClass, FxExposure: a.FxExposure}
}

// AssignedUnderlying is what the user says a security follows: an asset of the
// rules table or a security such as US:RGTI.
type AssignedUnderlying struct {
	Market     Market `json:"market" enum:"KR,US"`
	Code       string `json:"code"`
	Underlying string `json:"underlying"`
}

// DefaultLimit is the concentration limit of every underlying without its own.
const DefaultLimit = "default"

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
	// Leverage is how many times its underlying the security moves in a day: 1
	// for a stock, -1 for an inverse fund. Nil when unknown, which is not 1.
	Leverage *decimal.Decimal
	// Both nil when the provider did not say, as in snapshots from before they were read.
	DailyProfitLoss     *decimal.Decimal
	ProfitLossAfterCost *decimal.Decimal // after the commission and tax of selling now
}

// ItemKind names one lookup of a capture besides the holdings.
type ItemKind string

const (
	ItemCashKRW ItemKind = "cash:KRW"
	ItemCashUSD ItemKind = "cash:USD"
	ItemFX      ItemKind = "fx"
)

func CashItem(c Currency) ItemKind { return ItemKind("cash:" + string(c)) }

type ItemStatus string

const (
	ItemOK        ItemStatus = "ok"
	ItemFailed    ItemStatus = "failed"
	ItemDuplicate ItemStatus = "duplicate"
)

// Item is one lookup's outcome. Value is nil when nothing usable came back; a
// real zero balance is ok with 0. A failed fx item keeps the fallback rate used.
type Item struct {
	Kind   ItemKind
	Status ItemStatus
	Value  *decimal.Decimal
	Detail string // never upstream text: it may carry account numbers
}

// Account is one brokerage account. ProviderRef is the provider's handle, not the account number.
type Account struct {
	ID          string
	ProviderRef string
	Masked      string
	CreatedAt   time.Time
}

// Snapshot is an account read at one moment. It is append-only once saved.
// The provider fills Source, Holdings and Items; the app stamps the rest.
type Snapshot struct {
	ID            string
	AccountID     string
	Source        string // mock or live
	CapturedAt    time.Time
	AccountMasked string
	Holdings      []Holding
	Items         []Item
}

type CashState int

const (
	CashKnown CashState = iota
	CashMissing
	CashDuplicate
)

func (s Snapshot) item(k ItemKind) (Item, bool) {
	for _, i := range s.Items {
		if i.Kind == k {
			return i, true
		}
	}
	return Item{}, false
}

// CashFor reads one currency's cash. Only CashKnown carries an amount.
func (s Snapshot) CashFor(c Currency) (amount decimal.Decimal, state CashState) {
	i, ok := s.item(CashItem(c))
	switch {
	case ok && i.Status == ItemDuplicate:
		return decimal.Zero, CashDuplicate
	case !ok || i.Status != ItemOK || i.Value == nil:
		return decimal.Zero, CashMissing
	}
	return *i.Value, CashKnown
}

// Fx reads the USD/KRW rate and where it came from. Without an fx item the rate is 0.
func (s Snapshot) Fx() (decimal.Decimal, FxSource) {
	i, ok := s.item(ItemFX)
	switch {
	case !ok || i.Value == nil:
		return decimal.Zero, FxUnknown
	case i.Status != ItemOK:
		return *i.Value, FxConfigFallback
	}
	return *i.Value, FxFetched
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
	q.Notices = append(q.CashNotices(), q.FxNotices()...)
	return q
}

func (q DataQuality) CashComplete() bool { return len(q.MissingCash) == 0 && len(q.DuplicateCash) == 0 }

// IsComplete: usable for comparisons, plans and saved strategies.
func (q DataQuality) IsComplete() bool { return q.CashComplete() && !q.FxEstimated }

// CashNotices has one line per currency whose cash is unknown.
func (q DataQuality) CashNotices() []string {
	out := []string{}
	for _, c := range q.MissingCash {
		out = append(out, fmt.Sprintf("%s 매수 가능 금액 조회 실패: 빠짐 (0원이 아님). 총액·비중은 이 현금을 뺀 불완전 값", c))
	}
	for _, c := range q.DuplicateCash {
		out = append(out, fmt.Sprintf("%s 매수 가능 금액 중복 항목: 빠짐으로 처리. 총액·비중은 이 현금을 뺀 불완전 값", c))
	}
	return out
}

// FxNotices has one line when the rate is not a fetched one.
func (q DataQuality) FxNotices() []string {
	if !q.FxEstimated {
		return nil
	}
	return []string{fmt.Sprintf("USD/KRW 환율이 %s입니다: 달러 자산의 원화 환산·비중은 추정 값", q.FxSource.labelKo())}
}
