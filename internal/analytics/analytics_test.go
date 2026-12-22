package analytics

import (
	"testing"
	"time"

	"github.com/shopspring/decimal"

	"github.com/1ncarnati0n/PBai_backEnd/internal/domain"
	"github.com/1ncarnati0n/PBai_backEnd/internal/marketdata"
)

func d(s string) decimal.Decimal { return decimal.RequireFromString(s) }

// The sample of legacy-rust analytics.rs:788-806.
func sample(cash ...marketdata.CashLookup) domain.Snapshot {
	return sampleAt("1400", cash...)
}

func sampleAt(fx string, cash ...marketdata.CashLookup) domain.Snapshot {
	rate := d(fx)
	return domain.Snapshot{
		Source: "mock", CapturedAt: time.Unix(0, 0).UTC(),
		Holdings: []domain.Holding{
			{Market: domain.MarketKR, Code: "005930", Name: "삼성전자", Currency: domain.KRW,
				Quantity: d("10"), AvgPrice: d("70000"), LastPrice: d("75000"), Evaluation: d("750000"), Purchase: d("700000"), ProfitLoss: d("50000")},
			{Market: domain.MarketKR, Code: "360750", Name: "TIGER 미국S&P500", Currency: domain.KRW,
				Quantity: d("100"), AvgPrice: d("18000"), LastPrice: d("20000"), Evaluation: d("2000000"), Purchase: d("1800000"), ProfitLoss: d("200000")},
			{Market: domain.MarketUS, Code: "VOO", Name: "Vanguard S&P 500 ETF", Currency: domain.USD,
				Quantity: d("4"), AvgPrice: d("450"), LastPrice: d("500"), Evaluation: d("2000"), Purchase: d("1800"), ProfitLoss: d("200")},
		},
		Items: append(marketdata.CashItems(cash...), domain.Item{Kind: domain.ItemFX, Status: domain.ItemOK, Value: &rate}),
	}
}

var fullCash = []marketdata.CashLookup{{Currency: domain.KRW, Amount: d("250000")}, {Currency: domain.USD, Amount: d("500")}}

func eq(t *testing.T, name string, got decimal.Decimal, want string) {
	t.Helper()
	if !got.Equal(d(want)) {
		t.Errorf("%s = %s, want %s", name, got, want)
	}
}

func TestTwoTrackTotalsAndEffectiveFx(t *testing.T) {
	a := Compute(sample(fullCash...), nil)
	eq(t, "track A total", a.TrackA.TotalKRW, "3000000.00")
	eq(t, "track B total USD", *a.TrackB.TotalUSD, "2500.00")
	eq(t, "track B total KRW", a.TrackB.TotalKRW, "3500000.00")
	eq(t, "total", a.TotalKRW, "6500000.00")
	eq(t, "USD effective", a.CurrencyExposure.USDEffectivePct, "84.62")
	eq(t, "KRW effective", a.CurrencyExposure.KRWEffectivePct, "15.38")
	if !a.Quality.IsComplete() {
		t.Error("full sample must be complete")
	}
	if a.Holdings[0].Code != "VOO" { // 2,800,000 KRW is the largest
		t.Errorf("holdings not sorted by KRW value: first is %s", a.Holdings[0].Code)
	}
}

func TestMissingCashStaysMissing(t *testing.T) {
	a := Compute(sample(fullCash[0]), nil)
	if len(a.Quality.MissingCash) != 1 || a.Quality.MissingCash[0] != domain.USD || a.Quality.TotalsComplete {
		t.Fatalf("quality = %+v", a.Quality)
	}
	if a.TrackB.CashKRW != nil || a.TotalCashKRW != nil || a.TotalCashPct != nil || a.Geography.CashPct != nil {
		t.Error("missing cash must stay null, not 0")
	}
	eq(t, "track A cash", *a.TrackA.CashKRW, "250000.00")
	eq(t, "partial total", a.TotalKRW, "5800000.00")
	for _, c := range a.TrackB.AssetClasses {
		if c.AssetClass == domain.USDCash && c.ValueKRW != nil {
			t.Error("USD cash class must be null")
		}
	}
}

func TestRealZeroCashIsKnown(t *testing.T) {
	a := Compute(sample(marketdata.CashLookup{Currency: domain.KRW}, marketdata.CashLookup{Currency: domain.USD}), nil)
	if !a.Quality.TotalsComplete || a.TotalCashKRW == nil || !a.TotalCashKRW.IsZero() {
		t.Fatalf("real zero cash must be a known 0: quality %+v cash %v", a.Quality, a.TotalCashKRW)
	}
}

func TestDuplicateCashIsMissing(t *testing.T) {
	a := Compute(sample(append(fullCash, marketdata.CashLookup{Currency: domain.KRW, Amount: d("1")})...), nil)
	if len(a.Quality.DuplicateCash) != 1 || a.TrackA.CashKRW != nil {
		t.Fatalf("duplicate KRW cash must read as missing: %+v", a.Quality)
	}
}

func TestNonPositiveFxIsReplacedAndEstimated(t *testing.T) {
	a := Compute(sampleAt("0", fullCash...), nil)
	eq(t, "fx", a.FxUSDKRW, "1400")
	if a.Quality.FxSource != domain.FxConfigFallback || !a.Quality.FxEstimated || a.Quality.IsComplete() {
		t.Fatalf("quality = %+v", a.Quality)
	}
}

// rust_decimal round_dp is banker's rounding; the golden values above don't hit a tie.
func TestRoundsHalfToEven(t *testing.T) {
	eq(t, "0.125", round2(d("0.125")), "0.12")
	eq(t, "0.135", round2(d("0.135")), "0.14")
	eq(t, "pct of zero", pct(d("5"), decimal.Zero), "0")
}
