package toss

import (
	"context"
	"errors"
	"testing"

	"github.com/1ncarnati0n/PBai_backEnd/internal/domain"
	"github.com/1ncarnati0n/PBai_backEnd/internal/marketdata"
)

func TestSecurities(t *testing.T) {
	f, p := start(t)
	p.listGap = 0
	const path = "/api/v1/stocks/all?market="
	row := func(code, name string) reply {
		return reply{200, `{"result":[{"symbol":"` + code + `","name":"` + name + `","securityType":"STOCK","isCommonShare":true,"isinCode":"x"}]}`}
	}
	f.replies[path+"KOSPI"], f.replies[path+"KOSDAQ"] = row("005930", "삼성전자"), row("0001A0", "덕양")
	f.replies[path+"NYSE"], f.replies[path+"NASDAQ"], f.replies[path+"AMEX"] = row("BRK.B", " 버크셔 "), row("AAPL", "애플"), row("SPY", "")
	f.replies[path+"KR_ETC"], f.replies[path+"US_ETC"] = reply{200, `{"result":[]}`}, reply{200, `{"result":[]}`}
	all, err := p.Securities(context.Background())
	if err != nil || len(all) != 5 {
		t.Fatalf("%+v, %v", all, err)
	}
	if all[1] != (domain.Security{Market: domain.MarketKR, Code: "0001A0", Name: "덕양", Exchange: "KOSDAQ", Kind: "STOCK"}) || all[2].Name != "버크셔" || all[4].Name != "SPY" || all[4].Market != domain.MarketUS {
		t.Errorf("%+v", all)
	}

	f.replies[path+"NASDAQ"] = reply{200, `{"result":[]}`}
	if _, err := p.Securities(context.Background()); !errors.Is(err, marketdata.ErrUpstream) {
		t.Errorf("an empty main exchange passed: %v", err)
	}
}
