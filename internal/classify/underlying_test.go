package classify

import (
	"testing"

	"github.com/1ncarnati0n/PBai_backEnd/internal/domain"
)

func TestUnderlying(t *testing.T) {
	for _, c := range []struct {
		m                domain.Market
		code, name, want string
		rule             bool
	}{
		{domain.MarketKR, "144600", "KODEX 은선물(H)", "silver", true},
		{domain.MarketKR, "530062", "삼성 인버스 2X 은 선물 ETN(H)", "silver", true},
		{domain.MarketKR, "091170", "KODEX 은행", "KR:091170", false}, // a bank fund, not silver
		{domain.MarketKR, "411060", "ACE KRX금현물", "gold", true},
		{domain.MarketKR, "360750", "TIGER 미국S&P500", "sp500", true},
		{domain.MarketKR, "0", "TIGER 미국S&P500타겟데일리커버드콜", "KR:0", false},
		{domain.MarketKR, "122630", "KODEX 레버리지", "kospi200", true},
		{domain.MarketKR, "005930", "삼성전자", "KR:005930", false},
		{domain.MarketKR, "005935", "삼성전자우", "KR:005930", true},
		{domain.MarketUS, "agq", "AGQ", "silver", true},
		{domain.MarketUS, "BMNU", "BMNU", "US:BMNR", true},
		{domain.MarketUS, "XYZ", "KODEX 은선물", "US:XYZ", false},
	} {
		if id, rule := Underlying(KeyOf(c.m, c.code), c.name); id != c.want || rule != c.rule {
			t.Errorf("%s %s = %s, %v", c.code, c.name, id, rule)
		}
	}
}

// Every rule must point at something a user could also choose.
func TestUnderlyingTable(t *testing.T) {
	for code, id := range underlyings.codes {
		if !securityID.MatchString(code) || !ValidUnderlying(id) {
			t.Errorf("%s → %s", code, id)
		}
	}
	for _, id := range []string{"", "gold ", "unknown", "JP:7203", "US:rgti", "US:"} {
		if ValidUnderlying(id) {
			t.Errorf("%q accepted", id)
		}
	}
}
