package toss

import (
	"context"
	"errors"
	"testing"

	"github.com/1ncarnati0n/PBai_backEnd/internal/domain"
	"github.com/1ncarnati0n/PBai_backEnd/internal/marketdata"
)

const firstPage = "/api/v1/transactions?limit=100"

// Rows follow the examples of the official spec.
func TestTransactions(t *testing.T) {
	f, p := start(t)
	p.pageGap = 0
	f.replies[firstPage] = reply{200, `{"result":{"transactions":[
{"transactionType":"BUY","marketCountry":"US","currency":"USD","symbol":"AAPL","assetClass":"STOCK","isinCode":"US0378331005","quantity":"3","filledPrice":null,"amount":"567.36","commission":"0.57","tax":"0","netAmount":"567.93","exchangeRate":null,"settlementDate":"2026-10-05","settled":false,"transactionTime":null,"isCancellation":false}
],"nextCursor":"a+b/c=","hasNext":true}}`}
	// A short or empty page is not the end.
	f.replies["/api/v1/transactions?cursor=a%2Bb%2Fc%3D&limit=100"] = reply{200, `{"result":{"transactions":[],"nextCursor":"z","hasNext":true}}`}
	f.replies["/api/v1/transactions?cursor=z&limit=100"] = reply{200, `{"result":{"transactions":[
{"transactionType":"DEPOSIT","marketCountry":"KR","currency":"KRW","symbol":null,"assetClass":null,"isinCode":null,"quantity":null,"filledPrice":null,"amount":"1000","commission":"0","tax":"0","netAmount":"1000","exchangeRate":null,"settlementDate":"2026-09-30","settled":true,"transactionTime":"2026-09-30T06:30:00+09:00","isCancellation":true},
{"transactionType":"NEW_KIND","marketCountry":"KR","currency":"KRW","symbol":null,"assetClass":null,"isinCode":null,"quantity":null,"filledPrice":null,"amount":null,"commission":"0","tax":"0","netAmount":null,"exchangeRate":null,"settlementDate":"2026-09-29","settled":true,"transactionTime":"2026-09-29T06:30:00+09:00","isCancellation":false}
],"nextCursor":null,"hasNext":false}}`}
	rows, truncated, err := p.Transactions(context.Background(), "7")
	if err != nil || truncated || len(rows) != 3 {
		t.Fatalf("rows = %+v, %v, %v", rows, truncated, err)
	}
	if b := rows[0]; b.Type != domain.TxBuy || b.Settled || b.At != nil || b.Price != nil || b.Net.String() != "567.93" || b.Code != "AAPL" {
		t.Errorf("unsettled buy = %+v", b)
	}
	if d := rows[1]; d.Type != domain.TxDeposit || !d.Cancelled || !d.Settled || d.AssetClass != "" {
		t.Errorf("cancelled deposit = %+v", d)
	}
	if rows[2].Type != domain.TxOther {
		t.Errorf("unknown kind = %+v", rows[2])
	}
}

func TestTransactionsRefusesWhatItCannotAddUp(t *testing.T) {
	row := func(s string) string {
		return `{"result":{"transactions":[` + s + `],"nextCursor":null,"hasNext":false}}`
	}
	for name, body := range map[string]string{
		"no amount":     row(`{"transactionType":"DEPOSIT","marketCountry":"KR","currency":"KRW","settlementDate":"2026-09-30","settled":true}`),
		"no day":        row(`{"transactionType":"DEPOSIT","marketCountry":"KR","currency":"KRW","netAmount":"1","settled":true}`),
		"no state":      row(`{"transactionType":"DEPOSIT","marketCountry":"KR","currency":"KRW","netAmount":"1","settlementDate":"2026-09-30"}`),
		"other money":   row(`{"transactionType":"DEPOSIT","marketCountry":"JP","currency":"JPY","netAmount":"1","settlementDate":"2026-09-30","settled":true}`),
		"no end":        `{"result":{"transactions":[]}}`,
		"next, no mark": `{"result":{"transactions":[],"nextCursor":null,"hasNext":true}}`,
	} {
		f, p := start(t)
		f.replies[firstPage] = reply{200, body}
		if _, _, err := p.Transactions(context.Background(), "7"); !errors.Is(err, marketdata.ErrUpstream) {
			t.Errorf("%s: err = %v", name, err)
		}
	}
}

func TestCommissions(t *testing.T) {
	f, p := start(t)
	f.replies["/api/v1/commissions"] = reply{200, `{"result":[{"marketCountry":"KR","commissionRate":"0.00015","startDate":"2026-01-01","endDate":"2026-12-31"},{"marketCountry":"US","commissionRate":"0.001","startDate":null,"endDate":null}]}`}
	got, err := p.Commissions(context.Background(), "7")
	if err != nil || len(got) != 2 || got[0].RatePct.String() != "0.015" || got[0].Until != "2026-12-31" || got[1].RatePct.String() != "0.1" || got[1].Until != "" {
		t.Errorf("commissions = %+v, %v", got, err)
	}
}
