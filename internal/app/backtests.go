package app

import (
	"context"
	"encoding/json"
	"errors"
	"fmt"
	"slices"
	"sync"
	"time"

	"github.com/google/uuid"
	"github.com/shopspring/decimal"

	"github.com/1ncarnati0n/PBai_backEnd/internal/analytics"
	"github.com/1ncarnati0n/PBai_backEnd/internal/domain"
	"github.com/1ncarnati0n/PBai_backEnd/internal/marketdata"
)

// ErrHistory: the publishers of long history did not answer as expected.
var ErrHistory = marketdata.ErrHistory

const (
	// backtestEngine goes up when the same spec and data would give other numbers.
	backtestEngine = 1
	backtestList   = 100
	// minBacktestMonths: under this, a yearly figure says little.
	minBacktestMonths = 24
)

type BacktestStore interface {
	AddHistorySets(ctx context.Context, sets []domain.HistorySet) error
	LatestHistorySet(ctx context.Context, key domain.HistoryKey) (domain.HistorySet, error)
	AddBacktest(ctx context.Context, b domain.Backtest) error
	Backtest(ctx context.Context, id string) (domain.Backtest, error)
	Backtests(ctx context.Context, limit int) ([]domain.Backtest, error)
	BacktestTries(ctx context.Context) (int, error)
}

type Backtests struct {
	store  BacktestStore
	reader marketdata.HistoryReader
	now    func() time.Time
	mu     sync.Mutex // one download at a time
}

func NewBacktests(store BacktestStore, reader marketdata.HistoryReader) *Backtests {
	return &Backtests{store: store, reader: reader, now: time.Now}
}

type BacktestDataView struct {
	Assets   []BacktestAssetView `json:"assets" doc:"What can be held; empty until data is downloaded"`
	Sources  []HistorySource     `json:"sources" doc:"What was downloaded, and whom to cite"`
	WonFrom  string              `json:"wonFrom" doc:"First date results can be measured in won; empty without data"`
	Defaults domain.BacktestSpec `json:"defaults"`
	Tries    int                 `json:"tries" doc:"Different specs run so far"`
}

type BacktestAssetView struct {
	ID    domain.BacktestAsset `json:"id" enum:"us_stock,exus_stock,us_bond,us_bill"`
	Label string               `json:"label"`
	Note  string               `json:"note" doc:"What the figures are, and what they leave out"`
	From  string               `json:"from"`
	To    string               `json:"to"`
}

type HistorySource struct {
	SetID      string            `json:"setId"`
	Key        domain.HistoryKey `json:"key"`
	Provider   string            `json:"provider" enum:"public,mock"`
	Source     string            `json:"source"`
	CapturedAt time.Time         `json:"capturedAt"`
	LastDate   string            `json:"lastDate"`
}

var backtestAssets = map[domain.BacktestAsset]struct{ label, note string }{
	domain.USStock:   {"미국 주식", "미국 상장 주식 전체, 배당 포함. ETF 보수는 빼지 않았습니다"},
	domain.ExUSStock: {"미국 밖 선진국 주식", "선진국 주식(한국 제외), 배당 포함, 달러 기준. ETF 보수는 빼지 않았습니다"},
	domain.USBond:    {"미국 10년 국채", "금리만으로 어림한 수익률입니다"},
	domain.USBill:    {"미국 단기국채", "1개월 만기 미국 국채. 원화 현금이 아니라 달러 자산입니다"},
}

type BacktestSummary struct {
	ID        string              `json:"id"`
	CreatedAt time.Time           `json:"createdAt"`
	Spec      domain.BacktestSpec `json:"spec"`
	From      string              `json:"from" doc:"The day before the first return"`
	To        string              `json:"to"`
	Months    int                 `json:"months"`
	AfterTax  BacktestFigures     `json:"afterTax"`
	Mock      bool                `json:"mock" doc:"Run on invented data"`
	// Confidence is judged by the attempts made since as well.
	ConfidencePct *decimal.Decimal `json:"confidencePct" nullable:"true" doc:"How probable it is that the strategy truly earns more than the same weights left alone, after tax, given how many specs were tried (deflated Sharpe ratio). Null when it is not compared: it is the same thing"`
}

type BacktestView struct {
	BacktestSummary
	Dates   []string        `json:"dates" doc:"Month ends of values, the start first"`
	Runs    []BacktestRun   `json:"runs" doc:"The strategy, then what it is compared with"`
	Sources []HistorySource `json:"sources"`
	Notes   []string        `json:"notes" doc:"What the figures assume or leave out"`
	Tries   int             `json:"tries"`
}

type BacktestRun struct {
	ID        string            `json:"id" enum:"strategy,left_alone,equal,us_stock"`
	Label     string            `json:"label"`
	BeforeTax BacktestFigures   `json:"beforeTax" doc:"After trading costs only"`
	AfterTax  BacktestFigures   `json:"afterTax" doc:"With tax each year, and on selling everything at the end"`
	Values    []decimal.Decimal `json:"values" doc:"Before tax, 100 at the start, one per date"`
}

type BacktestFigures struct {
	Multiple         decimal.Decimal `json:"multiple" doc:"End over start"`
	CAGRPct          decimal.Decimal `json:"cagrPct" doc:"A year, compounded"`
	VolatilityPct    decimal.Decimal `json:"volatilityPct" doc:"Of monthly returns, a year"`
	Sharpe           decimal.Decimal `json:"sharpe" doc:"Return over US bills for each unit of volatility, a year"`
	MaxDrawdownPct   decimal.Decimal `json:"maxDrawdownPct" doc:"Between daily closes"`
	PeakDate         string          `json:"peakDate"`
	TroughDate       string          `json:"troughDate"`
	UnderwaterMonths int             `json:"underwaterMonths" doc:"Longest time below an earlier month end"`
	WorstYearPct     decimal.Decimal `json:"worstYearPct"`
	WorstYear        string          `json:"worstYear" doc:"Empty when no calendar year is whole"`
	TurnoverPct      decimal.Decimal `json:"turnoverPct" doc:"Swapped a year, of what was held"`
	FirstHalfPct     decimal.Decimal `json:"firstHalfPct" doc:"A year, in the first half of the period"`
	SecondHalfPct    decimal.Decimal `json:"secondHalfPct"`
}

// stored is what a backtest's result column holds.
type stored struct {
	From   string          `json:"from"`
	To     string          `json:"to"`
	Months int             `json:"months"`
	Mock   bool            `json:"mock"`
	Dates  []string        `json:"dates"`
	Runs   []BacktestRun   `json:"runs"`
	Source []HistorySource `json:"sources"`
	Notes  []string        `json:"notes"`
	Edge   *analytics.Edge `json:"edge"`
}

type BacktestsView struct {
	Items []BacktestSummary `json:"items" doc:"Newest first"`
	Tries int               `json:"tries"`
}

func (b *Backtests) load(ctx context.Context) (analytics.Market, []HistorySource, error) {
	raw := map[domain.HistoryKey][]domain.HistoryPoint{}
	var sources []HistorySource
	for _, k := range domain.HistoryKeys {
		s, err := b.store.LatestHistorySet(ctx, k)
		if err != nil {
			return analytics.Market{}, nil, err
		}
		raw[k] = s.Points
		sources = append(sources, HistorySource{SetID: s.ID, Key: k, Provider: s.Provider, Source: s.Source, CapturedAt: s.CapturedAt, LastDate: s.Points[len(s.Points)-1].Date})
	}
	m, err := analytics.NewMarket(raw)
	return m, sources, err
}

// Data says what can be tested, without downloading anything.
func (b *Backtests) Data(ctx context.Context) (BacktestDataView, error) {
	pct := func(s string) decimal.Decimal { return decimal.RequireFromString(s) }
	v := BacktestDataView{Assets: []BacktestAssetView{}, Sources: []HistorySource{}, Defaults: domain.BacktestSpec{
		Weights:   []domain.BacktestWeight{{Asset: domain.USStock, Pct: pct("60")}, {Asset: domain.USBond, Pct: pct("40")}},
		Rebalance: "yearly", Currency: domain.KRW, StartKRW: pct("100000000"),
		CostPct: pct("0.1"), GainsTaxPct: pct("22"), DeductionKRW: pct("2500000"), IncomeTaxPct: pct("15.4"), DividendYieldPct: pct("1.5"),
	}}
	var err error
	if v.Tries, err = b.store.BacktestTries(ctx); err != nil {
		return v, err
	}
	m, sources, err := b.load(ctx)
	if errors.Is(err, ErrNotFound) {
		return v, nil
	}
	if err != nil {
		return v, err
	}
	v.Sources = sources
	last := m.Dates[len(m.Dates)-1]
	for _, a := range domain.BacktestAssets {
		if h, ok := m.Assets[a]; ok && h.First < len(m.Dates) {
			v.Assets = append(v.Assets, BacktestAssetView{ID: a, Label: backtestAssets[a].label, Note: backtestAssets[a].note, From: m.Dates[h.First], To: last})
		}
	}
	if i := slices.IndexFunc(m.FX, func(r float64) bool { return r > 0 }); i >= 0 {
		v.WonFrom = m.Dates[i]
	}
	return v, nil
}

// Refresh downloads every series and keeps those that changed.
func (b *Backtests) Refresh(ctx context.Context) (BacktestDataView, error) {
	b.mu.Lock()
	defer b.mu.Unlock()
	at := b.now().UTC()
	sets, err := b.reader.History(ctx)
	if err != nil {
		return BacktestDataView{}, err
	}
	var changed []domain.HistorySet
	for _, s := range sets {
		old, err := b.store.LatestHistorySet(ctx, s.Key)
		if err != nil && !errors.Is(err, ErrNotFound) {
			return BacktestDataView{}, err
		}
		if err == nil && old.Provider == s.Provider {
			if slices.Equal(old.Points, s.Points) {
				continue
			}
			if s.Points[len(s.Points)-1].Date < old.Points[len(old.Points)-1].Date || len(s.Points) < len(old.Points)*99/100 {
				return BacktestDataView{}, fmt.Errorf("%w: %s came back shorter than before", ErrHistory, s.Key)
			}
		}
		id, err := uuid.NewV7()
		if err != nil {
			return BacktestDataView{}, err
		}
		s.ID, s.CapturedAt = id.String(), at
		changed = append(changed, s)
	}
	if err := b.store.AddHistorySets(ctx, changed); err != nil {
		return BacktestDataView{}, err
	}
	return b.Data(ctx)
}

// ready is load for someone about to run a backtest.
func (b *Backtests) ready(ctx context.Context) (analytics.Market, []HistorySource, error) {
	m, sources, err := b.load(ctx)
	if errors.Is(err, ErrNotFound) {
		err = fmt.Errorf("%w: 과거 자료를 먼저 내려받으세요", ErrInvalid)
	}
	return m, sources, err
}

// tried says whether the same rules were run before, over any period or cost, and how many specs were.
func (b *Backtests) tried(ctx context.Context, spec domain.BacktestSpec) (bool, int, error) {
	n, err := b.store.BacktestTries(ctx)
	if err != nil {
		return false, 0, err
	}
	all, err := b.store.Backtests(ctx, -1) // every one
	if err != nil {
		return false, 0, err
	}
	for _, kept := range all {
		var old domain.BacktestSpec
		if err := json.Unmarshal([]byte(kept.Spec), &old); err != nil {
			return false, 0, err
		}
		if sameRules(old, spec) {
			return true, n, nil
		}
	}
	return false, n, nil
}

func (b *Backtests) summary(ctx context.Context, id string) (BacktestSummary, error) {
	v, err := b.Get(ctx, id)
	return v.BacktestSummary, err
}

// Run tests the spec and keeps the attempt, whatever came of it.
func (b *Backtests) Run(ctx context.Context, spec domain.BacktestSpec) (BacktestView, error) {
	v, _, err := b.run(ctx, spec)
	return v, err
}

func (b *Backtests) run(ctx context.Context, spec domain.BacktestSpec) (BacktestView, *analytics.Edge, error) {
	spec, err := normalise(spec)
	if err != nil {
		return BacktestView{}, nil, err
	}
	m, sources, err := b.ready(ctx)
	if err != nil {
		return BacktestView{}, nil, err
	}
	result, err := runBacktest(m, spec)
	if err != nil {
		return BacktestView{}, nil, err
	}
	result.Source = sources
	result.Mock = slices.ContainsFunc(sources, func(s HistorySource) bool { return s.Provider == "mock" })

	id, err := uuid.NewV7()
	if err != nil {
		return BacktestView{}, nil, err
	}
	kept := domain.Backtest{ID: id.String(), CreatedAt: b.now().UTC(), Engine: backtestEngine}
	for _, s := range sources {
		kept.Sets = append(kept.Sets, s.SetID)
	}
	text, err := json.Marshal(spec)
	if err != nil {
		return BacktestView{}, nil, err
	}
	kept.Spec = string(text)
	if text, err = json.Marshal(result); err != nil {
		return BacktestView{}, nil, err
	}
	kept.Result = string(text)
	if err := b.store.AddBacktest(ctx, kept); err != nil {
		return BacktestView{}, nil, err
	}
	v, err := b.view(ctx, kept)
	return v, result.Edge, err
}

func (b *Backtests) Get(ctx context.Context, id string) (BacktestView, error) {
	kept, err := b.store.Backtest(ctx, id)
	if err != nil {
		return BacktestView{}, err
	}
	return b.view(ctx, kept)
}

func (b *Backtests) List(ctx context.Context) (BacktestsView, error) {
	v := BacktestsView{Items: []BacktestSummary{}}
	var err error
	if v.Tries, err = b.store.BacktestTries(ctx); err != nil {
		return v, err
	}
	all, err := b.store.Backtests(ctx, backtestList)
	if err != nil {
		return v, err
	}
	for _, kept := range all {
		s, _, err := summary(kept, v.Tries)
		if err != nil {
			return v, err
		}
		v.Items = append(v.Items, s)
	}
	return v, nil
}

func (b *Backtests) view(ctx context.Context, kept domain.Backtest) (BacktestView, error) {
	tries, err := b.store.BacktestTries(ctx)
	if err != nil {
		return BacktestView{}, err
	}
	s, r, err := summary(kept, tries)
	return BacktestView{BacktestSummary: s, Dates: r.Dates, Runs: r.Runs, Sources: r.Source, Notes: r.Notes, Tries: tries}, err
}

func summary(kept domain.Backtest, tries int) (BacktestSummary, stored, error) {
	s := BacktestSummary{ID: kept.ID, CreatedAt: kept.CreatedAt}
	var r stored
	if err := errors.Join(json.Unmarshal([]byte(kept.Spec), &s.Spec), json.Unmarshal([]byte(kept.Result), &r)); err != nil {
		return s, r, err
	}
	s.From, s.To, s.Months, s.Mock, s.AfterTax = r.From, r.To, r.Months, r.Mock, r.Runs[0].AfterTax
	if r.Edge != nil {
		c := decimal.NewFromFloat(r.Edge.Confidence(tries) * 100).Round(1)
		s.ConfidencePct = &c
	}
	return s, r, nil
}

// normalise checks the spec and writes equal ones the same way.
func normalise(s domain.BacktestSpec) (domain.BacktestSpec, error) {
	bad := func(text string) (domain.BacktestSpec, error) { return s, fmt.Errorf("%w: %s", ErrInvalid, text) }
	hundred, sum := decimal.NewFromInt(100), decimal.Zero
	given := map[domain.BacktestAsset]decimal.Decimal{}
	for _, w := range s.Weights {
		if _, twice := given[w.Asset]; twice || backtestAssets[w.Asset].label == "" {
			return bad("자산이 두 번 들어 있거나 모르는 자산입니다")
		}
		if w.Pct.IsNegative() {
			return bad("비중은 0% 이상이어야 합니다")
		}
		given[w.Asset], sum = w.Pct, sum.Add(w.Pct)
	}
	if !sum.Equal(hundred) {
		return bad(fmt.Sprintf("비중의 합이 100%%여야 합니다. 지금 %s%%입니다", sum))
	}
	s.Weights = nil
	for _, a := range domain.BacktestAssets {
		if w := given[a]; w.IsPositive() {
			s.Weights = append(s.Weights, domain.BacktestWeight{Asset: a, Pct: canonical(w)})
		}
	}
	if len(s.Weights) == 1 {
		s.Rebalance = "none" // nothing to restore
		if s.Weights[0].Asset == domain.USBill {
			s.TrendMonths = 0
		}
	}
	if s.TrendMonths < 0 || s.TrendMonths == 1 || s.TrendMonths > 24 {
		return bad("추세 규칙은 2개월에서 24개월 평균까지입니다")
	}
	if s.Rebalance != "none" && s.Rebalance != "monthly" && s.Rebalance != "yearly" {
		return bad("비중을 되돌리는 주기를 고르세요")
	}
	if s.Currency != domain.KRW && s.Currency != domain.USD {
		return bad("기준 통화는 원화나 달러입니다")
	}
	for _, month := range []string{s.From, s.To} {
		if month != "" {
			if _, err := time.Parse("2006-01", month); err != nil {
				return bad("기간은 2007-01처럼 연도와 달로 적으세요")
			}
		}
	}
	for _, f := range []struct {
		v        *decimal.Decimal
		min, max int64
		name     string
	}{
		{&s.CostPct, 0, 5, "거래 비용(%)"}, {&s.GainsTaxPct, 0, 60, "양도세율(%)"}, {&s.IncomeTaxPct, 0, 60, "배당 · 이자 세율(%)"},
		{&s.DividendYieldPct, 0, 10, "배당률(%)"}, {&s.DeductionKRW, 0, 1_000_000_000, "공제액"}, {&s.StartKRW, 10_000, 1_000_000_000_000, "시작 금액"},
	} {
		if f.v.LessThan(decimal.NewFromInt(f.min)) || f.v.GreaterThan(decimal.NewFromInt(f.max)) {
			return bad(fmt.Sprintf("%s은(는) %d에서 %d 사이여야 합니다", f.name, f.min, f.max))
		}
		*f.v = canonical(*f.v)
	}
	return s, nil
}

// canonical writes 10 and 10.00 alike.
func canonical(d decimal.Decimal) decimal.Decimal { return decimal.RequireFromString(d.String()) }

func runBacktest(m analytics.Market, s domain.BacktestSpec) (stored, error) {
	r := stored{Dates: []string{}}
	weights := map[domain.BacktestAsset]float64{}
	for _, w := range s.Weights {
		weights[w.Asset] = w.Pct.InexactFloat64() / 100
	}
	strategy := analytics.Rules{Weights: weights, Rebalance: s.Rebalance, TrendMonths: s.TrendMonths}
	krw := s.Currency == domain.KRW

	start, ok := m.Earliest(strategy, krw)
	if !ok {
		return r, fmt.Errorf("%w: 고른 자산의 자료가 없습니다", ErrInvalid)
	}
	if s.From != "" {
		// Returns of the first month count from the close before it.
		i := slices.IndexFunc(m.Dates, func(d string) bool { return d[:7] >= s.From }) - 1
		if i < start {
			// The month after the first possible day is the first whole one.
			first, _ := time.Parse(time.DateOnly, m.Dates[start][:7]+"-01")
			return r, fmt.Errorf("%w: 이 설정은 %s부터 계산할 수 있습니다", ErrInvalid, first.AddDate(0, 1, 0).Format("2006-01"))
		}
		start = i
	}
	end := len(m.Dates) - 1
	if s.To != "" {
		if s.To > m.Dates[end][:7] {
			return r, fmt.Errorf("%w: 자료가 %s까지 있습니다", ErrInvalid, m.Dates[end][:7])
		}
		for end > 0 && m.Dates[end][:7] > s.To {
			end--
		}
	}
	bills := analytics.Rules{Weights: map[domain.BacktestAsset]float64{domain.USBill: 1}, Rebalance: "none"}
	free := m.Simulate(bills, analytics.Costs{}, krw, start, max(end, start))
	dates, _ := m.Monthly(free)
	r.Dates, r.From, r.To, r.Months = dates, m.Dates[start], m.Dates[end], len(dates)-1
	if r.Months < minBacktestMonths {
		return r, fmt.Errorf("%w: 기간이 %d개월보다 짧아 한 해 수익률을 말하기 어렵습니다", ErrInvalid, minBacktestMonths)
	}

	fraction := func(d decimal.Decimal) float64 { return d.InexactFloat64() / 100 }
	costs := analytics.Costs{Trade: fraction(s.CostPct), GainsTax: fraction(s.GainsTaxPct), IncomeTax: fraction(s.IncomeTaxPct), DividendYield: fraction(s.DividendYieldPct)}
	if krw {
		costs.Deduction = s.DeductionKRW.InexactFloat64() / s.StartKRW.InexactFloat64()
	}

	rules := []struct {
		id, label string
		analytics.Rules
	}{{"strategy", "이 전략", strategy}}
	if s.TrendMonths > 0 || s.Rebalance != "none" {
		rules = append(rules, struct {
			id, label string
			analytics.Rules
		}{"left_alone", "같은 비중으로 사서 그대로", analytics.Rules{Weights: weights, Rebalance: "none"}})
	}
	if len(weights) > 1 {
		even := map[domain.BacktestAsset]float64{}
		for a := range weights {
			even[a] = 1 / float64(len(weights))
		}
		rules = append(rules, struct {
			id, label string
			analytics.Rules
		}{"equal", "똑같이 나눠 해마다 되돌림", analytics.Rules{Weights: even, Rebalance: "yearly"}})
	}
	if weights[domain.USStock] != 1 {
		// The same period, and it has data whenever anything else does.
		rules = append(rules, struct {
			id, label string
			analytics.Rules
		}{"us_stock", "미국 주식만 사서 그대로", analytics.Rules{Weights: map[domain.BacktestAsset]float64{domain.USStock: 1}, Rebalance: "none"}})
	}
	var taxed []analytics.Path
	for _, x := range rules {
		before, after := m.Simulate(x.Rules, costs.Untaxed(), krw, start, end), m.Simulate(x.Rules, costs, krw, start, end)
		run := BacktestRun{ID: x.id, Label: x.label, BeforeTax: figures(m.Describe(before, free)), AfterTax: figures(m.Describe(after, free))}
		_, values := m.Monthly(before)
		for _, v := range values {
			run.Values = append(run.Values, decimal.NewFromFloat(v*100).Round(2))
		}
		r.Runs = append(r.Runs, run)
		taxed = append(taxed, after)
	}
	if rules[len(rules)-1].id != "strategy" && rules[1].id == "left_alone" {
		if e, ok := m.EdgeOver(taxed[0], taxed[1]); ok {
			r.Edge = &e
		}
	}
	r.Notes = backtestNotes(s, weights)
	return r, nil
}

func figures(s analytics.BacktestStats) BacktestFigures {
	d := func(v float64) decimal.Decimal { return decimal.NewFromFloat(v).Round(2) }
	return BacktestFigures{
		Multiple: d(s.Multiple), CAGRPct: d(s.CAGR), VolatilityPct: d(s.Volatility), Sharpe: d(s.Sharpe),
		MaxDrawdownPct: d(s.MaxDrawdown), PeakDate: s.PeakDate, TroughDate: s.TroughDate, UnderwaterMonths: s.Underwater,
		WorstYearPct: d(s.WorstYear), WorstYear: s.WorstYearName, TurnoverPct: d(s.Turnover), FirstHalfPct: d(s.FirstHalf), SecondHalfPct: d(s.SecondHalfCAGR),
	}
}

func backtestNotes(s domain.BacktestSpec, weights map[domain.BacktestAsset]float64) []string {
	notes := []string{
		"월말 종가로 판단하고 다음 거래일 종가에 사고팝니다.",
		"처음에 한 번 넣은 돈입니다. 다달이 더 넣는 돈은 넣지 않았습니다.",
		"지수의 수익률이라 ETF 보수, 호가 차이, 환전 비용은 빠져 있습니다. 실제는 이보다 낮습니다.",
	}
	if s.TrendMonths > 0 {
		notes = append(notes, fmt.Sprintf("월말에 최근 %d개월 월말 평균보다 높지 않은 자산은 미국 단기국채로 바꿉니다. 평균은 달러 가격으로 봅니다.", s.TrendMonths))
	}
	if s.Currency == domain.KRW {
		notes = append(notes, "환율은 그날 뉴욕 정오 값이고, 환헤지는 하지 않습니다.")
	} else {
		notes = append(notes, "달러 기준에서는 해마다 빼 주는 공제액을 적용하지 않습니다.")
	}
	if s.GainsTaxPct.IsPositive() || s.IncomeTaxPct.IsPositive() {
		notes = append(notes, "세금은 어림입니다. 양도세를 그해 말에 내고 손실은 다음 해로 넘기지 않으며, 지금의 세율과 공제액을 과거에도 적용했습니다.")
	}
	if s.IncomeTaxPct.IsPositive() && (weights[domain.USStock] > 0 || weights[domain.ExUSStock] > 0) {
		notes = append(notes, fmt.Sprintf("주식 배당은 해마다 %s%%로 가정했습니다. 자료에 배당이 따로 없습니다.", s.DividendYieldPct))
	}
	if weights[domain.USBond] > 0 {
		notes = append(notes, "10년 국채 수익률은 금리만으로 어림했습니다.")
	}
	return notes
}
