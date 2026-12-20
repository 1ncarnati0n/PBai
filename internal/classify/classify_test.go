package classify

import (
	"testing"

	"github.com/1ncarnati0n/PBai_backEnd/internal/domain"
)

// Cases ported from legacy-rust classifier.rs:117-205.
func TestClassify(t *testing.T) {
	kr := func(code, name string) domain.Holding {
		return domain.Holding{Market: domain.MarketKR, Code: code, Name: name, Currency: domain.KRW}
	}
	us := func(code, name string) domain.Holding {
		return domain.Holding{Market: domain.MarketUS, Code: code, Name: name, Currency: domain.USD}
	}
	cases := []struct {
		h     domain.Holding
		class domain.AssetClass
		fx    domain.FxExposure
	}{
		{kr("005930", "삼성전자"), domain.KREquity, domain.KRWPure},
		{kr("360750", "TIGER 미국S&P500"), domain.KRListedGlobalETF, domain.KRWUnhedgedGlobal},
		{kr("379810", "KODEX 미국나스닥100(H)"), domain.KRListedGlobalETF, domain.KRWHedgedGlobal},
		{kr("144600", "KODEX 은선물(H)"), domain.KRListedGlobalETF, domain.KRWHedgedGlobal},
		{kr("0101N0", "TIGER 미국테크TOP10"), domain.KRListedGlobalETF, domain.KRWUnhedgedGlobal}, // letter-mixed code stays KR
		{us("NVDA", "NVIDIA Corporation"), domain.USEquity, domain.USDDirect},
		{us("VOO", "Vanguard S&P 500"), domain.USETF, domain.USDDirect},
		{us("AGQ", "ProShares Ultra Silver"), domain.USETF, domain.USDDirect},
		{us("BITX", "2x Bitcoin Strategy"), domain.USETF, domain.USDDirect},
	}
	for _, c := range cases {
		got := Classify(c.h, nil)
		if got.AssetClass != c.class || got.FxExposure != c.fx || got.Track != c.class.Track() {
			t.Errorf("%s %s: got %+v, want %s/%s", c.h.Code, c.h.Name, got, c.class, c.fx)
		}
	}
}

func TestOverrideWins(t *testing.T) {
	h := domain.Holding{Market: domain.MarketKR, Code: "069500", Name: "KODEX 200 미국"}
	want := domain.Classification{Track: domain.KRWTrack, AssetClass: domain.KREquity, FxExposure: domain.KRWPure}
	if got := Classify(h, Overrides{{domain.MarketKR, "069500"}: want}); got != want {
		t.Fatalf("got %+v, want %+v", got, want)
	}
	// Same code on the other market is a different security.
	if got := Classify(domain.Holding{Market: domain.MarketUS, Code: "069500"}, Overrides{{domain.MarketKR, "069500"}: want}); got == want {
		t.Fatal("override leaked across markets")
	}
}
