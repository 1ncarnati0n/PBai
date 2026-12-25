package toss

import (
	"context"
	"errors"
	"fmt"
	"net/http"
	"net/http/httptest"
	"strings"
	"sync"
	"testing"

	"github.com/1ncarnati0n/PBai_backEnd/internal/domain"
	"github.com/1ncarnati0n/PBai_backEnd/internal/marketdata"
)

// Shapes and numbers follow the examples of the official spec.
const (
	holdings = `{"result":{"totalPurchaseAmount":{"krw":"6500000","usd":null},"items":[
{"symbol":"0101N0","name":"국내","marketCountry":"KR","currency":"KRW","quantity":"100","lastPrice":"72000","averagePurchasePrice":"65000","marketValue":{"purchaseAmount":"6500000","amount":"7200000","amountAfterCost":"7050000"},"profitLoss":{"amount":"700000","rate":"0.1077"},"cost":{"commission":"1","tax":null}},
{"symbol":"AAPL","name":"Apple Inc.","marketCountry":"US","currency":"USD","quantity":"10.5","lastPrice":"178.5","averagePurchasePrice":"155.3","marketValue":{"purchaseAmount":"1553","amount":"1785","amountAfterCost":"1771.43"},"profitLoss":{"amount":"232","rate":"0.1494"}}]}}`
	fxOK = `{"result":{"baseCurrency":"USD","quoteCurrency":"KRW","rate":"1380.5","midRate":"1375"}}`
)

type reply struct {
	status int
	body   string
}

// fake is a Toss server where only the newest token works, as at the real one.
type fake struct {
	mu      sync.Mutex
	issued  int
	valid   string
	calls   map[string]int
	replies map[string]reply // by path plus query
	first   map[string]reply // the first answer, before replies
	t       *testing.T
}

func start(t *testing.T) (*fake, *Provider) {
	f := &fake{t: t, calls: map[string]int{}, first: map[string]reply{}, replies: map[string]reply{
		"/api/v1/accounts":                                         {200, `{"result":[{"accountNo":"12345678901","accountSeq":7,"accountType":"BROKERAGE"}]}`},
		"/api/v1/holdings":                                         {200, holdings},
		"/api/v1/buying-power?currency=KRW":                        {200, `{"result":{"currency":"KRW","cashBuyingPower":"0"}}`},
		"/api/v1/buying-power?currency=USD":                        {200, `{"result":{"currency":"USD","cashBuyingPower":"3500.5"}}`},
		"/api/v1/exchange-rate?baseCurrency=USD&quoteCurrency=KRW": {200, fxOK},
		"/api/v1/stocks?symbols=0101N0%2CAAPL":                     {200, `{"result":[{"symbol":"AAPL","securityType":"STOCK","leverageFactor":null},{"symbol":"0101N0","securityType":"ETF","leverageFactor":"2"}]}`},
	}}
	srv := httptest.NewServer(f)
	t.Cleanup(srv.Close)
	p := New("id", "secret")
	p.base = srv.URL
	return f, p
}

func (f *fake) ServeHTTP(w http.ResponseWriter, r *http.Request) {
	f.mu.Lock()
	defer f.mu.Unlock()
	key := r.URL.RequestURI()
	f.calls[key]++
	rep, ok := f.first[key]
	delete(f.first, key)
	if key == "/oauth2/token" {
		if !ok && (r.Method != http.MethodPost || r.FormValue("client_id") != "id" || r.FormValue("client_secret") != "secret" || r.FormValue("grant_type") != "client_credentials") {
			f.t.Error("bad token request")
		}
		if !ok {
			f.issued++
			f.valid = fmt.Sprintf("t%d", f.issued)
			rep = reply{200, `{"access_token":"` + f.valid + `","token_type":"Bearer","expires_in":86400}`}
		}
	} else {
		if r.Method != http.MethodGet {
			f.t.Errorf("%s %s: the provider must only read", r.Method, key)
		}
		if needs := strings.Contains(key, "holdings") || strings.Contains(key, "buying-power") || strings.Contains(key, "transactions") || strings.Contains(key, "commissions"); needs && r.Header.Get("X-Tossinvest-Account") != "7" {
			f.t.Errorf("%s: account header %q", key, r.Header.Get("X-Tossinvest-Account"))
		}
		if !ok {
			rep = f.replies[key]
		}
		if r.Header.Get("Authorization") != "Bearer "+f.valid {
			rep = reply{401, `{"error":{"code":"token-revoked","message":"m"}}`}
		}
	}
	if rep.status == 429 {
		w.Header().Set("Retry-After", "1")
	}
	w.WriteHeader(rep.status)
	fmt.Fprint(w, rep.body)
}

func TestReadsAccount(t *testing.T) {
	f, p := start(t)
	ctx := context.Background()
	refs, err := p.Accounts(ctx)
	if err != nil || len(refs) != 1 || refs[0] != (marketdata.AccountRef{Ref: "7", Masked: "*******8901"}) {
		t.Fatalf("accounts = %+v, %v", refs, err)
	}
	s, err := p.Read(ctx, "7")
	if err != nil {
		t.Fatal(err)
	}
	if s.Source != "live" || len(s.Holdings) != 2 {
		t.Fatalf("snapshot = %+v", s)
	}
	// A KR code with a letter stays won, and a fractional quantity stays exact.
	kr, us := s.Holdings[0], s.Holdings[1]
	if kr.Market != domain.MarketKR || kr.Currency != domain.KRW || kr.Code != "0101N0" || kr.Evaluation.String() != "7200000" || kr.ProfitLoss.String() != "700000" || kr.Purchase.String() != "6500000" {
		t.Errorf("KR = %+v", kr)
	}
	if us.Market != domain.MarketUS || us.Quantity.String() != "10.5" || us.LastPrice.String() != "178.5" || us.AvgPrice.String() != "155.3" {
		t.Errorf("US = %+v", us)
	}
	if v, st := s.CashFor(domain.KRW); st != domain.CashKnown || !v.IsZero() {
		t.Errorf("a real 0 KRW reads as %s, %v", v, st)
	}
	if v, st := s.CashFor(domain.USD); st != domain.CashKnown || v.String() != "3500.5" {
		t.Errorf("USD = %s, %v", v, st)
	}
	if v, src := s.Fx(); src != domain.FxFetched || v.String() != "1375" {
		t.Errorf("fx = %s %s, want midRate", v, src)
	}
	if f.issued != 1 {
		t.Errorf("issued %d tokens, want one shared token", f.issued)
	}
}

func TestCashAndFxDegrade(t *testing.T) {
	f, p := start(t)
	f.replies["/api/v1/buying-power?currency=KRW"] = reply{200, `{"result":{"currency":"KRW","cashBuyingPower":null}}`}
	f.replies["/api/v1/buying-power?currency=USD"] = reply{500, `{"error":{"code":"x","message":"account 12345678901"}}`}
	f.replies["/api/v1/exchange-rate?baseCurrency=USD&quoteCurrency=KRW"] = reply{200, `{"result":{"baseCurrency":"USD","quoteCurrency":"KRW"}}`}
	s, err := p.Read(context.Background(), "7")
	if err != nil {
		t.Fatal(err)
	}
	for _, c := range domain.CashCurrencies {
		if _, st := s.CashFor(c); st != domain.CashMissing {
			t.Errorf("%s cash state = %v, want missing", c, st)
		}
	}
	for _, i := range s.Items {
		if i.Status != domain.ItemFailed || i.Value != nil || strings.Contains(i.Detail, "1234") {
			t.Errorf("item = %+v", i)
		}
	}
	if _, src := s.Fx(); src == domain.FxFetched {
		t.Error("a missing rate reads as fetched")
	}
}

func TestRejectsUnusableHoldings(t *testing.T) {
	for name, body := range map[string]string{
		"unknown market":   strings.Replace(holdings, `"US"`, `"JP"`, 1),
		"crossed currency": strings.Replace(holdings, `"KRW","quantity"`, `"USD","quantity"`, 1),
		"missing amount":   strings.Replace(holdings, `"quantity":"100",`, "", 1),
		"no items":         `{"result":{}}`,
		"null result":      `{"result":null}`,
	} {
		f, p := start(t)
		f.replies["/api/v1/holdings"] = reply{200, body}
		if _, err := p.Read(context.Background(), "7"); !errors.Is(err, marketdata.ErrUpstream) {
			t.Errorf("%s: err = %v", name, err)
		}
	}
}

// Calls that lose the same token must issue one new token, not revoke each other's.
func TestConcurrentCallsShareOneReissue(t *testing.T) {
	f, p := start(t)
	ctx := context.Background()
	if _, err := p.Accounts(ctx); err != nil {
		t.Fatal(err)
	}
	f.mu.Lock()
	f.valid = "revoked elsewhere"
	f.mu.Unlock()
	var wg sync.WaitGroup
	for range 20 {
		wg.Go(func() {
			if _, err := p.Accounts(ctx); err != nil {
				t.Error(err)
			}
		})
	}
	wg.Wait()
	if f.issued != 2 {
		t.Errorf("issued %d tokens, want 2", f.issued)
	}
}

func TestErrors(t *testing.T) {
	ctx := context.Background()
	const path = "/api/v1/accounts"

	f, p := start(t)
	f.first["/oauth2/token"] = reply{403, `{"error":"access_denied","error_description":"IP address not allowed"}`}
	_, err := p.Accounts(ctx)
	if !errors.Is(err, marketdata.ErrForbidden) || !strings.Contains(err.Error(), "access_denied") || f.calls[path] != 0 {
		t.Errorf("unregistered IP: %v", err)
	}

	f, p = start(t)
	f.first["/oauth2/token"] = reply{401, `{"error":"invalid_client"}`}
	if _, err = p.Accounts(ctx); !errors.Is(err, marketdata.ErrCredentials) || f.calls["/oauth2/token"] != 1 {
		t.Errorf("bad key: %v after %d tries", err, f.calls["/oauth2/token"])
	}

	f, p = start(t)
	f.first[path] = reply{429, `{}`}
	if _, err = p.Accounts(ctx); err != nil || f.calls[path] != 2 {
		t.Errorf("one 429 should be waited out: %v", err)
	}

	f, p = start(t)
	f.replies[path] = reply{429, `{}`}
	var limited *marketdata.RateLimitError
	if _, err = p.Accounts(ctx); !errors.As(err, &limited) || f.calls[path] != 2 {
		t.Errorf("repeated 429: %v", err)
	}

	f, p = start(t)
	f.replies[path] = reply{500, `{"error":{"code":"boom","message":"account 12345678901"}}`}
	if _, err = p.Accounts(ctx); !errors.Is(err, marketdata.ErrUpstream) || strings.Contains(err.Error(), "12345678901") {
		t.Errorf("500: %v", err)
	}
}
