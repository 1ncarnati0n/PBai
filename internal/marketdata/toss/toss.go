// Package toss reads accounts from the Toss Securities Open API (spec 1.2.32).
// Read only: it sends GETs and the token POST, and has no order calls.
package toss

import (
	"context"
	"encoding/json"
	"errors"
	"fmt"
	"io"
	"net/http"
	"net/url"
	"strconv"
	"strings"
	"sync"
	"time"

	"github.com/shopspring/decimal"

	"github.com/1ncarnati0n/PBai_backEnd/internal/domain"
	"github.com/1ncarnati0n/PBai_backEnd/internal/marketdata"
)

const (
	baseURL = "https://openapi.tossinvest.com"
	// tokenMargin renews early, so a token does not expire in flight.
	tokenMargin = time.Minute
	// maxWait is the longest Retry-After worth waiting out inside a request.
	maxWait = 3 * time.Second
	maxBody = 4 << 20
)

type Provider struct {
	base, id, secret string
	http             *http.Client
	listGap          time.Duration
	closeGap         time.Duration
	pageGap          time.Duration
	closes           closes

	// Toss keeps one valid token per client and issuing revokes the previous
	// one, so all calls share this token and only one issues at a time.
	mu      sync.Mutex
	token   string
	expires time.Time
}

func New(clientID, clientSecret string) *Provider {
	return &Provider{base: baseURL, id: clientID, secret: clientSecret, listGap: listGap, closeGap: closeGap, pageGap: pageGap, http: &http.Client{
		Timeout: 10 * time.Second,
		// The API does not redirect; following one could resend the secret elsewhere.
		CheckRedirect: func(*http.Request, []*http.Request) error { return http.ErrUseLastResponse },
	}}
}

func (p *Provider) Accounts(ctx context.Context) ([]marketdata.AccountRef, error) {
	var rows []struct {
		No  string `json:"accountNo"`
		Seq *int64 `json:"accountSeq"`
	}
	if err := p.get(ctx, "/api/v1/accounts", "", &rows); err != nil {
		return nil, err
	}
	out := make([]marketdata.AccountRef, len(rows))
	for i, r := range rows {
		if r.Seq == nil {
			return nil, fmt.Errorf("%w: account without accountSeq", marketdata.ErrUpstream)
		}
		out[i] = marketdata.AccountRef{Ref: strconv.FormatInt(*r.Seq, 10), Masked: mask(r.No)}
	}
	return out, nil
}

// mask keeps the last four digits, and nothing of a number too short to hide.
func mask(no string) string {
	if len(no) < 8 {
		return "****"
	}
	return strings.Repeat("*", len(no)-4) + no[len(no)-4:]
}

// Pointers tell an absent amount from a real 0.
type holding struct {
	Symbol   string           `json:"symbol"`
	Name     string           `json:"name"`
	Market   string           `json:"marketCountry"`
	Currency string           `json:"currency"`
	Quantity *decimal.Decimal `json:"quantity"`
	Last     *decimal.Decimal `json:"lastPrice"`
	Avg      *decimal.Decimal `json:"averagePurchasePrice"`
	Value    struct {
		Purchase *decimal.Decimal `json:"purchaseAmount"`
		Amount   *decimal.Decimal `json:"amount"`
	} `json:"marketValue"`
	ProfitLoss struct {
		Amount    *decimal.Decimal `json:"amount"`
		AfterCost *decimal.Decimal `json:"amountAfterCost"`
	} `json:"profitLoss"`
	Daily struct {
		Amount *decimal.Decimal `json:"amount"`
	} `json:"dailyProfitLoss"`
}

// Read fails when the holdings are unusable. Cash and the rate degrade to failed items.
func (p *Provider) Read(ctx context.Context, ref string) (domain.Snapshot, error) {
	var res struct {
		Items []holding `json:"items"`
	}
	if err := p.get(ctx, "/api/v1/holdings", ref, &res); err != nil {
		return domain.Snapshot{}, err
	}
	if res.Items == nil { // an account without holdings answers []
		return domain.Snapshot{}, fmt.Errorf("%w: holdings without items", marketdata.ErrUpstream)
	}
	s := domain.Snapshot{Source: "live", Holdings: make([]domain.Holding, len(res.Items))}
	for i, h := range res.Items {
		var err error
		if s.Holdings[i], err = h.toDomain(); err != nil {
			return domain.Snapshot{}, fmt.Errorf("%w: %w", marketdata.ErrUpstream, err)
		}
	}
	p.addLeverage(ctx, s.Holdings)
	s.Items = append(marketdata.CashItems(p.cash(ctx, ref, domain.KRW), p.cash(ctx, ref, domain.USD)), p.fx(ctx))
	return s, nil
}

// toDomain refuses what it does not know: guessing a market or currency from
// the symbol would convert won as dollars.
func (h holding) toDomain() (domain.Holding, error) {
	m, c := domain.Market(h.Market), domain.Currency(h.Currency)
	if !(m == domain.MarketKR && c == domain.KRW) && !(m == domain.MarketUS && c == domain.USD) {
		return domain.Holding{}, fmt.Errorf("holding %s: unsupported market %q with currency %q", h.Symbol, h.Market, h.Currency)
	}
	if h.Symbol == "" {
		return domain.Holding{}, errors.New("holding without symbol")
	}
	for _, v := range []*decimal.Decimal{h.Quantity, h.Avg, h.Last, h.Value.Amount, h.Value.Purchase, h.ProfitLoss.Amount} {
		if v == nil {
			return domain.Holding{}, fmt.Errorf("holding %s: missing amount", h.Symbol)
		}
	}
	return domain.Holding{Market: m, Code: h.Symbol, Name: h.Name, Currency: c,
		Quantity: *h.Quantity, AvgPrice: *h.Avg, LastPrice: *h.Last,
		Evaluation: *h.Value.Amount, Purchase: *h.Value.Purchase, ProfitLoss: *h.ProfitLoss.Amount,
		DailyProfitLoss: h.Daily.Amount, ProfitLossAfterCost: h.ProfitLoss.AfterCost}, nil
}

func (p *Provider) cash(ctx context.Context, ref string, c domain.Currency) marketdata.CashLookup {
	var res struct {
		Currency domain.Currency  `json:"currency"`
		Amount   *decimal.Decimal `json:"cashBuyingPower"`
	}
	l := marketdata.CashLookup{Currency: c}
	l.Err = p.get(ctx, "/api/v1/buying-power?currency="+string(c), ref, &res)
	switch {
	case l.Err != nil:
	case res.Currency != c || res.Amount == nil:
		l.Err = fmt.Errorf("%w: unusable %s buying power", marketdata.ErrUpstream, c)
	default:
		l.Amount = *res.Amount
	}
	return l
}

// fx uses midRate, the reference rate. "rate" adds the spread for buying
// dollars, which would overstate what the holdings are worth. On failure no
// rate is stored; analytics then estimates and says so.
func (p *Provider) fx(ctx context.Context) domain.Item {
	var res struct {
		Base  string           `json:"baseCurrency"`
		Quote string           `json:"quoteCurrency"`
		Mid   *decimal.Decimal `json:"midRate"`
	}
	err := p.get(ctx, "/api/v1/exchange-rate?baseCurrency=USD&quoteCurrency=KRW", "", &res)
	q := marketdata.Quote{Base: res.Base, Quote: res.Quote}
	if res.Mid != nil {
		q.Rate = *res.Mid
	}
	item := marketdata.FxItem(q, err, decimal.Zero)
	if item.Status != domain.ItemOK {
		item.Value, item.Detail = nil, "no usable rate"
	}
	return item
}

// get decodes the "result" of a GET. It retries once after a refused token or
// a short rate limit.
func (p *Provider) get(ctx context.Context, path, account string, out any) error {
	for attempt := 0; ; attempt++ {
		token, err := p.accessToken(ctx)
		if err != nil {
			return err
		}
		req, err := http.NewRequestWithContext(ctx, http.MethodGet, p.base+path, nil)
		if err != nil {
			return err
		}
		req.Header.Set("Authorization", "Bearer "+token)
		if account != "" {
			req.Header.Set("X-Tossinvest-Account", account)
		}
		status, body, err := p.send(req)
		var limited *marketdata.RateLimitError
		switch {
		case err == nil:
			env := struct {
				Result any `json:"result"`
			}{out}
			if err := json.Unmarshal(body, &env); err != nil {
				return fmt.Errorf("%w: decode %s: %w", marketdata.ErrUpstream, path, err)
			}
			return nil
		case attempt == 0 && status == http.StatusUnauthorized:
			p.drop(token)
		case attempt == 0 && errors.As(err, &limited) && limited.RetryAfter <= maxWait:
			select {
			case <-ctx.Done():
				return ctx.Err()
			case <-time.After(limited.RetryAfter):
			}
		default:
			return err
		}
	}
}

func (p *Provider) accessToken(ctx context.Context) (string, error) {
	p.mu.Lock()
	defer p.mu.Unlock()
	if p.token != "" && time.Now().Before(p.expires) {
		return p.token, nil
	}
	form := url.Values{"grant_type": {"client_credentials"}, "client_id": {p.id}, "client_secret": {p.secret}}
	req, err := http.NewRequestWithContext(ctx, http.MethodPost, p.base+"/oauth2/token", strings.NewReader(form.Encode()))
	if err != nil {
		return "", err
	}
	req.Header.Set("Content-Type", "application/x-www-form-urlencoded")
	_, body, err := p.send(req)
	if err != nil {
		return "", err
	}
	var res struct {
		Token   string `json:"access_token"`
		Seconds int64  `json:"expires_in"`
	}
	if err := json.Unmarshal(body, &res); err != nil || res.Token == "" {
		return "", fmt.Errorf("%w: unusable token response", marketdata.ErrUpstream)
	}
	p.token, p.expires = res.Token, time.Now().Add(time.Duration(res.Seconds)*time.Second-tokenMargin)
	return p.token, nil
}

// drop forgets a refused token unless another call already replaced it;
// issuing again then would revoke the replacement.
func (p *Provider) drop(token string) {
	p.mu.Lock()
	defer p.mu.Unlock()
	if p.token == token {
		p.token = ""
	}
}

// send returns the body of a 200. Errors carry the status and Toss's error
// code only: messages and bodies could hold account data.
func (p *Provider) send(req *http.Request) (int, []byte, error) {
	res, err := p.http.Do(req)
	if err != nil {
		return 0, nil, fmt.Errorf("%w: %w", marketdata.ErrUpstream, err)
	}
	defer res.Body.Close()
	body, err := io.ReadAll(io.LimitReader(res.Body, maxBody))
	if err != nil {
		return res.StatusCode, nil, fmt.Errorf("%w: %w", marketdata.ErrUpstream, err)
	}
	kind := marketdata.ErrUpstream
	switch res.StatusCode {
	case http.StatusOK:
		return res.StatusCode, body, nil
	case http.StatusTooManyRequests:
		wait, _ := strconv.Atoi(res.Header.Get("Retry-After"))
		return res.StatusCode, nil, &marketdata.RateLimitError{RetryAfter: time.Duration(max(wait, 1)) * time.Second}
	case http.StatusUnauthorized:
		kind = marketdata.ErrCredentials
	case http.StatusForbidden:
		kind = marketdata.ErrForbidden
	}
	code := errorCode(body)
	if code == "stock-not-found" {
		kind = marketdata.ErrUnknownSymbol
	}
	return res.StatusCode, nil, fmt.Errorf("%w: %s %s: %d %s", kind, req.Method, req.URL.Path, res.StatusCode, code)
}

// errorCode reads {"error":{"code":"x"}} from the API or {"error":"x"} from the token endpoint.
func errorCode(body []byte) string {
	var api struct {
		Error struct {
			Code string `json:"code"`
		} `json:"error"`
	}
	if json.Unmarshal(body, &api) == nil {
		return api.Error.Code
	}
	var oauth struct {
		Error string `json:"error"`
	}
	_ = json.Unmarshal(body, &oauth)
	return oauth.Error
}
