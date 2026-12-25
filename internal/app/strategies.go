package app

import (
	"context"
	"encoding/json"
	"errors"
	"fmt"
	"maps"
	"slices"
	"strings"
	"sync"
	"time"

	"github.com/google/uuid"
	"github.com/shopspring/decimal"

	"github.com/1ncarnati0n/PBai_backEnd/internal/analytics"
	"github.com/1ncarnati0n/PBai_backEnd/internal/domain"
	"github.com/1ncarnati0n/PBai_backEnd/internal/marketdata"
)

// None of these numbers come from research; they are design choices
// (docs/history.md). A few months cannot show that a strategy is good: the
// paper run looks for faults in the data and the calculation.
const (
	paperMonths    = 3
	paperDecisions = 3
	maxPapers      = 2
	paperStale     = 8 * 24 * time.Hour // longer than any run of market holidays
	paperRetry     = 6 * time.Hour      // when the market had no new day
)

type StrategyStore interface {
	CoolingStore
	AddStrategy(ctx context.Context, x domain.Strategy) error
	Strategies(ctx context.Context) ([]domain.Strategy, error)
	StrategyEvents(ctx context.Context) ([]domain.StrategyEvent, error)
	AddStrategyRecords(ctx context.Context, events []domain.StrategyEvent, days []domain.PaperDay) error
	PaperDays(ctx context.Context, strategyID string) ([]domain.PaperDay, error)
	Candidate(ctx context.Context, id string) (domain.Candidate, error)
}

// Strategies takes a strategy from a written card to use: backtest, paper run,
// the user's approval, and back again. It never orders anything.
type Strategies struct {
	store      StrategyStore
	backtests  *Backtests
	principles *Principles
	alerts     *Alerts
	reader     marketdata.BarReader
	now        func() time.Time
	mu         sync.Mutex           // one change at a time
	looked     map[string]time.Time // when each run last asked for prices in vain
}

func NewStrategies(s StrategyStore, b *Backtests, p *Principles, a *Alerts, r marketdata.BarReader) *Strategies {
	return &Strategies{store: s, backtests: b, principles: p, alerts: a, reader: r, now: time.Now, looked: map[string]time.Time{}}
}

// instruments are the funds whose prices a paper run follows, one per asset of the backtest.
var instruments = []domain.Instrument{
	{Asset: domain.USStock, Market: domain.MarketUS, Code: "VTI", Name: "Vanguard Total Stock Market ETF"},
	{Asset: domain.ExUSStock, Market: domain.MarketUS, Code: "VEA", Name: "Vanguard FTSE Developed Markets ETF"},
	{Asset: domain.USBond, Market: domain.MarketUS, Code: "IEF", Name: "iShares 7-10 Year Treasury Bond ETF"},
	{Asset: domain.USBill, Market: domain.MarketUS, Code: "BIL", Name: "SPDR Bloomberg 1-3 Month T-Bill ETF"},
}

type StrategiesView struct {
	Items           []StrategyView            `json:"items" doc:"Newest first"`
	Current         string                    `json:"current" doc:"Id of the strategy in use; empty for none"`
	Previous        string                    `json:"previous" doc:"Id of the one in use before it, to go back to; empty for none"`
	NextDecision    *time.Time                `json:"nextDecision" nullable:"true" doc:"Before this, only a defect is reason to approve another; null when it can be decided now"`
	Automation      domain.StrategyAutomation `json:"automation" enum:"propose,backtest,paper" doc:"From the principles: the last step the system takes by itself"`
	SatelliteMaxPct decimal.Decimal           `json:"satelliteMaxPct" doc:"From the principles: the most a strategy with a trend rule may have"`
	Notice          string                    `json:"notice" doc:"Why a step was not taken by itself just now; empty otherwise"`
}

type StrategyView struct {
	ID          string              `json:"id"`
	CreatedAt   time.Time           `json:"createdAt"`
	Card        domain.StrategyCard `json:"card"`
	Instruments []domain.Instrument `json:"instruments" doc:"Whose prices the paper run follows"`
	TriedBefore bool                `json:"triedBefore" doc:"The same rules had been backtested before the card was written"`
	Tries       int                 `json:"tries" doc:"Different specs run by then"`
	State       string              `json:"state" enum:"registered,failed,tested,paper,active,former,dropped"`
	Test        *StrategyTest       `json:"test,omitempty"`
	Paper       *PaperView          `json:"paper,omitempty"`
	Use         *StrategyUse        `json:"use,omitempty" doc:"Only for the one in use"`
	Log         []StrategyNote      `json:"log" doc:"What was decided about it, oldest first"`
}

type StrategyTest struct {
	BacktestID    string           `json:"backtestId"`
	At            time.Time        `json:"at"`
	Passed        bool             `json:"passed"`
	Failures      []string         `json:"failures" doc:"Conditions of the card it did not meet"`
	Strategy      BacktestFigures  `json:"strategy" doc:"After tax"`
	LeftAlone     *BacktestFigures `json:"leftAlone,omitempty" doc:"The same weights left alone, after tax; absent when that is the strategy"`
	ConfidencePct *decimal.Decimal `json:"confidencePct" nullable:"true" doc:"As in the backtest, judged by the attempts made since as well"`
	YearsToTell   *int             `json:"yearsToTell" nullable:"true" doc:"How long results would have to be watched to show the edge is real, if it is half the backtest's; null when there was none"`
	Mock          bool             `json:"mock"`
}

type PaperView struct {
	From        string            `json:"from" doc:"Its first close, where it is worth 100"`
	To          string            `json:"to"`
	Mock        bool              `json:"mock" doc:"Follows invented prices"`
	Dates       []string          `json:"dates"`
	Values      []decimal.Decimal `json:"values" doc:"In dollars after trading costs, without dividends"`
	ChangePct   decimal.Decimal   `json:"changePct"`
	DrawdownPct decimal.Decimal   `json:"drawdownPct" doc:"Below its highest close now"`
	Checks      []PaperCheck      `json:"checks"`
	Ready       bool              `json:"ready" doc:"It can be approved"`
	Decisions   []PaperDecision   `json:"decisions" doc:"Newest first"`
	HoldingFrom string            `json:"holdingFrom" doc:"The month end whose decision holds now"`
	Holding     []BacktestWeight  `json:"holding"`
}

type BacktestWeight = domain.BacktestWeight

type PaperCheck struct {
	ID     string `json:"id" enum:"time,decisions,replay,data,revised,official"`
	Label  string `json:"label"`
	State  string `json:"state" enum:"ok,wait,bad,note" doc:"wait and bad stand in the way of approval; note does not"`
	Detail string `json:"detail"`
}

type PaperDecision struct {
	Date       string           `json:"date" doc:"The month end it was made on"`
	RecordedAt time.Time        `json:"recordedAt"`
	Weights    []BacktestWeight `json:"weights"`
	Changed    bool             `json:"changed" doc:"Different from the month before"`
	Rebalance  bool             `json:"rebalance" doc:"Time to restore the weights"`
	Late       bool             `json:"late" doc:"Recorded after the day it should have been traded"`
}

type StrategyUse struct {
	SharePct  decimal.Decimal   `json:"sharePct" doc:"Of the brokerage accounts, as approved"`
	Decision  Decision          `json:"decision" doc:"withheld: amounts are null"`
	AmountKRW *decimal.Decimal  `json:"amountKrw" nullable:"true"`
	Lines     []StrategyUseLine `json:"lines"`
	Over      bool              `json:"over" doc:"The principles now allow less"`
}

type StrategyUseLine struct {
	Asset     domain.BacktestAsset `json:"asset" enum:"us_stock,exus_stock,us_bond,us_bill"`
	Pct       decimal.Decimal      `json:"pct" doc:"Of the brokerage accounts"`
	AmountKRW *decimal.Decimal     `json:"amountKrw" nullable:"true"`
}

type StrategyNote struct {
	At       time.Time                `json:"at"`
	Kind     domain.StrategyEventKind `json:"kind" enum:"tested,paper,approved,reverted,dropped"`
	Note     string                   `json:"note" doc:"In the user's words; may be empty"`
	SharePct *decimal.Decimal         `json:"sharePct,omitempty"`
}

type ApproveInput struct {
	Current   string          `json:"current" doc:"The strategy in use as the caller saw it; empty for none"`
	SharePct  decimal.Decimal `json:"sharePct" pattern:"^[0-9]{1,3}([.][0-9]{1,2})?$" doc:"Of the brokerage accounts"`
	Note      string          `json:"note" minLength:"1" maxLength:"1000" doc:"Why"`
	Confirmed bool            `json:"confirmed" doc:"The user has read what a first request was refused with (428)"`
}

// Bodies of the events.
type (
	testedEvent struct {
		BacktestID  string           `json:"backtestId"`
		Failures    []string         `json:"failures"`
		Strategy    BacktestFigures  `json:"strategy"`
		LeftAlone   *BacktestFigures `json:"leftAlone"`
		YearsToTell *int             `json:"yearsToTell"`
		Mock        bool             `json:"mock"`
	}
	paperEvent struct { // prices from before the run, for the trend rule; the last date is its start
		Dates  []string                           `json:"dates"`
		Levels map[domain.BacktestAsset][]float64 `json:"levels"`
		Mock   bool                               `json:"mock"`
	}
	decisionEvent struct {
		Date      string           `json:"date"`
		Weights   []BacktestWeight `json:"weights"`
		Changed   bool             `json:"changed"`
		Rebalance bool             `json:"rebalance"`
		Late      bool             `json:"late"`
	}
	gapEvent struct {
		Date    string                 `json:"date"`
		Missing []domain.BacktestAsset `json:"missing"`
	}
	revisedEvent struct {
		Date  string               `json:"date"`
		Asset domain.BacktestAsset `json:"asset"`
		Was   float64              `json:"was"` // the day's return
		Now   float64              `json:"now"`
	}
	noteEvent struct {
		Note     string           `json:"note"`
		SharePct *decimal.Decimal `json:"sharePct,omitempty"`
	}
)

// course is a strategy with everything that happened to it.
type course struct {
	domain.Strategy
	state     string
	testedAt  time.Time
	tested    *testedEvent
	paper     *paperEvent
	decisions []PaperDecision
	gaps      []gapEvent
	revised   []revisedEvent
	log       []StrategyNote
	approved  bool
	dropped   bool
	share     decimal.Decimal // as last approved
}

// courses is all of them, and which are in use: each approval goes on top of
// the one before, and going back takes the top one off.
type courses struct {
	all        []*course
	stack      []string
	lastChoice *time.Time // the last approval
}

func (c courses) find(id string) *course {
	for _, x := range c.all {
		if x.ID == id {
			return x
		}
	}
	return nil
}

func (c courses) used(back int) string {
	if i := len(c.stack) - 1 - back; i >= 0 {
		return c.stack[i]
	}
	return ""
}

func (s *Strategies) read(ctx context.Context) (courses, error) {
	var out courses
	list, err := s.store.Strategies(ctx)
	if err != nil {
		return out, err
	}
	by := map[string]*course{}
	for _, x := range list {
		c := &course{Strategy: x}
		by[x.ID], out.all = c, append(out.all, c)
	}
	events, err := s.store.StrategyEvents(ctx)
	if err != nil {
		return out, err
	}
	for _, e := range events {
		c := by[e.StrategyID]
		var note noteEvent
		into := map[domain.StrategyEventKind]any{}
		tested, paper, decision, gap, revised := testedEvent{}, paperEvent{}, decisionEvent{}, gapEvent{}, revisedEvent{}
		into[domain.StrategyTested], into[domain.StrategyPaper], into[domain.StrategyDecision] = &tested, &paper, &decision
		into[domain.StrategyGap], into[domain.StrategyRevised] = &gap, &revised
		into[domain.StrategyApproved], into[domain.StrategyReverted], into[domain.StrategyDropped] = &note, &note, &note
		if into[e.Kind] == nil {
			return out, fmt.Errorf("strategy event %s has kind %q", e.ID, e.Kind)
		}
		if err := json.Unmarshal([]byte(e.Body), into[e.Kind]); err != nil {
			return out, fmt.Errorf("strategy event %s: %w", e.ID, err)
		}
		switch e.Kind {
		case domain.StrategyTested:
			c.tested, c.testedAt = &tested, e.At
		case domain.StrategyPaper:
			c.paper = &paper
		case domain.StrategyDecision:
			c.decisions = append(c.decisions, PaperDecision{decision.Date, e.At, decision.Weights, decision.Changed, decision.Rebalance, decision.Late})
			continue
		case domain.StrategyGap:
			c.gaps = append(c.gaps, gap)
			continue
		case domain.StrategyRevised:
			c.revised = append(c.revised, revised)
			continue
		case domain.StrategyApproved:
			at := e.At
			out.stack, out.lastChoice = append(out.stack, c.ID), &at
			c.approved, c.share = true, *note.SharePct
		case domain.StrategyReverted:
			out.stack = out.stack[:len(out.stack)-1]
		case domain.StrategyDropped:
			c.dropped = true
		}
		c.log = append(c.log, StrategyNote{At: e.At, Kind: e.Kind, Note: note.Note, SharePct: note.SharePct})
	}
	for _, c := range out.all {
		switch {
		case c.dropped:
			c.state = "dropped"
		case c.ID == out.used(0):
			c.state = "active"
		case c.approved:
			c.state = "former"
		case c.paper != nil:
			c.state = "paper"
		case c.tested == nil:
			c.state = "registered"
		case len(c.tested.Failures) > 0:
			c.state = "failed"
		default:
			c.state = "tested"
		}
	}
	return out, nil
}

// follows: its paper run is kept up. The one to go back to must be ready to use.
func (c courses) follows(x *course) bool {
	return x.state == "paper" || x.state == "active" || x.state == "former" && x.ID == c.used(1)
}

func (s *Strategies) event(id string, k domain.StrategyEventKind, body any) domain.StrategyEvent {
	text, err := json.Marshal(body)
	if err != nil {
		panic(err) // plain structs
	}
	return domain.StrategyEvent{ID: uuid.Must(uuid.NewV7()).String(), StrategyID: id, At: s.now().UTC(), Kind: k, Body: string(text)}
}

func (s *Strategies) add(ctx context.Context, e ...domain.StrategyEvent) error {
	return s.store.AddStrategyRecords(ctx, e, nil)
}

func rulesOf(s domain.BacktestSpec) analytics.Rules {
	w := map[domain.BacktestAsset]float64{}
	for _, x := range s.Weights {
		w[x.Asset] = x.Pct.InexactFloat64() / 100
	}
	return analytics.Rules{Weights: w, Rebalance: s.Rebalance, TrendMonths: s.TrendMonths}
}

func sameRules(a, b domain.BacktestSpec) bool {
	return a.Rebalance == b.Rebalance && a.TrendMonths == b.TrendMonths &&
		slices.EqualFunc(a.Weights, b.Weights, func(x, y BacktestWeight) bool { return x.Asset == y.Asset && x.Pct.Equal(y.Pct) })
}

// Register keeps the card, then goes as far as the principles let it by itself.
func (s *Strategies) Register(ctx context.Context, card domain.StrategyCard) (StrategiesView, error) {
	s.mu.Lock()
	defer s.mu.Unlock()
	bad := func(text string) (StrategiesView, error) {
		return StrategiesView{}, fmt.Errorf("%w: %s", ErrInvalid, text)
	}
	for _, t := range []*string{&card.Name, &card.Hypothesis, &card.Evidence, &card.DropWhen} {
		*t = strings.TrimSpace(*t)
	}
	if card.Name == "" || card.Hypothesis == "" {
		return bad("이름과, 왜 통할 것으로 보는지를 적으세요")
	}
	if !card.MaxDrawdownPct.IsPositive() || card.MaxDrawdownPct.GreaterThan(decimal.NewFromInt(100)) {
		return bad("버릴 낙폭은 0보다 크고 100 이하여야 합니다")
	}
	if card.MaxLagPct.IsNegative() || card.MaxLagPct.GreaterThan(decimal.NewFromInt(20)) {
		return bad("뒤처져도 되는 폭은 0에서 20 사이여야 합니다")
	}
	if card.CandidateID != "" {
		c, err := s.store.Candidate(ctx, card.CandidateID)
		if err != nil {
			return StrategiesView{}, err
		}
		if len(c.Body.Problems) > 0 {
			return bad("인용이나 규칙을 확인하지 못해 걸러진 후보입니다")
		}
	}
	var err error
	if card.Spec, err = normalise(card.Spec); err != nil {
		return StrategiesView{}, err
	}
	// Only to refuse what could never be tested; the figures are not looked at.
	m, _, err := s.backtests.ready(ctx)
	if err != nil {
		return StrategiesView{}, err
	}
	if _, err := runBacktest(m, card.Spec); err != nil {
		return StrategiesView{}, err
	}
	x := domain.Strategy{ID: uuid.Must(uuid.NewV7()).String(), CreatedAt: s.now().UTC(), Card: card}
	needed := rulesOf(card.Spec).Assets()
	for _, i := range instruments {
		if slices.Contains(needed, i.Asset) {
			x.Instruments = append(x.Instruments, i)
		}
	}
	if x.TriedBefore, x.Tries, err = s.backtests.tried(ctx, card.Spec); err != nil {
		return StrategiesView{}, err
	}
	if err := s.store.AddStrategy(ctx, x); err != nil {
		return StrategiesView{}, err
	}

	p, err := s.principles.Get(ctx)
	if err != nil {
		return StrategiesView{}, err
	}
	notice := ""
	if auto := p.Principles.StrategyAutomation; auto != domain.AutoPropose {
		// The card is kept whatever happens next; each step can be taken again by hand.
		if err := s.test(ctx, x.ID); err != nil {
			notice = "백테스트를 하지 못했습니다: " + err.Error()
		} else if auto == domain.AutoPaper {
			all, err := s.read(ctx)
			if err != nil {
				return StrategiesView{}, err
			}
			if all.find(x.ID).state == "tested" {
				if err := s.start(ctx, x.ID); err != nil {
					notice = "모의 운용을 시작하지 못했습니다: " + err.Error()
				}
			}
		}
	}
	v, err := s.settled(ctx)
	v.Notice = notice
	return v, err
}

// Test runs the card's backtest, which counts as a try like any other.
func (s *Strategies) Test(ctx context.Context, id string) (StrategiesView, error) {
	s.mu.Lock()
	defer s.mu.Unlock()
	if err := s.test(ctx, id); err != nil {
		return StrategiesView{}, err
	}
	return s.settled(ctx)
}

func (s *Strategies) test(ctx context.Context, id string) error {
	c, _, err := s.in(ctx, id, "registered")
	if err != nil {
		return err
	}
	v, edge, err := s.backtests.run(ctx, c.Card.Spec)
	if err != nil {
		return err
	}
	e := testedEvent{BacktestID: v.ID, Failures: []string{}, Strategy: v.Runs[0].AfterTax, Mock: v.Mock}
	if fell := e.Strategy.MaxDrawdownPct.Neg(); fell.GreaterThan(c.Card.MaxDrawdownPct) {
		e.Failures = append(e.Failures, fmt.Sprintf("낙폭이 %s%%로, 적어 둔 %s%%보다 깊었습니다", fell, c.Card.MaxDrawdownPct))
	}
	for _, r := range v.Runs {
		if r.ID != "left_alone" {
			continue
		}
		e.LeftAlone = &r.AfterTax
		if lag := r.AfterTax.CAGRPct.Sub(e.Strategy.CAGRPct); lag.GreaterThan(c.Card.MaxLagPct) {
			e.Failures = append(e.Failures, fmt.Sprintf("세금 뒤 한 해 수익률이 사서 그대로 둔 것보다 %s%%p 낮아, 적어 둔 %s%%p를 넘었습니다", lag, c.Card.MaxLagPct))
		}
	}
	if edge != nil {
		if y := edge.YearsToTell(); y > 0 && y < 10_000 {
			n := int(y + 0.5)
			e.YearsToTell = &n
		}
	}
	return s.add(ctx, s.event(id, domain.StrategyTested, e))
}

// StartPaper begins the paper run at the last finished close.
func (s *Strategies) StartPaper(ctx context.Context, id string) (StrategiesView, error) {
	s.mu.Lock()
	defer s.mu.Unlock()
	if err := s.start(ctx, id); err != nil {
		return StrategiesView{}, err
	}
	return s.settled(ctx)
}

func (s *Strategies) start(ctx context.Context, id string) error {
	c, all, err := s.in(ctx, id, "tested")
	if err != nil {
		return err
	}
	running := 0
	for _, x := range all.all {
		if x.state == "paper" {
			running++
		}
	}
	if running >= maxPapers {
		return fmt.Errorf("%w: 모의 운용은 한 번에 %d개까지입니다. 많이 돌릴수록 우연히 좋아 보이는 것이 나옵니다", ErrInvalid, maxPapers)
	}
	p, err := s.prices(ctx, c, false)
	if err != nil {
		return err
	}
	var dates []string
	for _, d := range p.dates {
		if len(p.missing(c, d)) == 0 {
			dates = append(dates, d)
		}
	}
	// Two months more than the average needs.
	keep := (c.Card.Spec.TrendMonths + 2) * 23
	dates = dates[max(0, len(dates)-keep):]
	e := paperEvent{Dates: dates, Levels: map[domain.BacktestAsset][]float64{}, Mock: p.mock}
	for _, i := range c.Instruments {
		for _, d := range dates {
			e.Levels[i.Asset] = append(e.Levels[i.Asset], p.close[i.Asset][d])
		}
	}
	if len(dates) == 0 {
		return fmt.Errorf("%w: 가격 자료가 없습니다", ErrInvalid)
	}
	if _, err := analytics.NewPaper(rulesOf(c.Card.Spec), e.Dates, e.Levels, len(dates)-1); errors.Is(err, analytics.ErrShortHistory) {
		return fmt.Errorf("%w: 추세 규칙의 평균을 낼 만큼 가격 자료가 길지 않습니다", ErrInvalid)
	} else if err != nil {
		return err
	}
	return s.add(ctx, s.event(id, domain.StrategyPaper, e))
}

// Approve puts the strategy in use for a share of the accounts. It changes no
// target and orders nothing.
func (s *Strategies) Approve(ctx context.Context, id string, in ApproveInput) (StrategiesView, error) {
	s.mu.Lock()
	defer s.mu.Unlock()
	bad := func(format string, a ...any) (StrategiesView, error) {
		return StrategiesView{}, fmt.Errorf("%w: "+format, append([]any{ErrInvalid}, a...)...)
	}
	c, all, err := s.in(ctx, id, "paper")
	if err != nil {
		return StrategiesView{}, err
	}
	if in.Current != all.used(0) {
		return StrategiesView{}, ErrConflict
	}
	view, err := s.paperView(ctx, c)
	if err != nil {
		return StrategiesView{}, err
	}
	if !view.Ready {
		return bad("모의 운용 점검이 끝나지 않았습니다")
	}
	in.Note = strings.TrimSpace(in.Note)
	if in.Note == "" {
		return bad("승인하는 까닭을 적으세요")
	}
	if !in.SharePct.IsPositive() || in.SharePct.GreaterThan(decimal.NewFromInt(100)) {
		return bad("맡길 비중은 0보다 크고 100 이하여야 합니다")
	}
	p, err := s.principles.Get(ctx)
	if err != nil {
		return StrategiesView{}, err
	}
	if most := p.Principles.SatelliteMaxPct; c.Card.Spec.TrendMonths > 0 && in.SharePct.GreaterThan(most) {
		return bad("투자 원칙이 정한 적극적 투자의 최대 비중이 %s%%입니다. 더 맡기려면 투자 원칙을 먼저 바꾸세요", most)
	}
	if next := nextDecision(all, p.Principles); next != nil && s.now().Before(*next) && c.Card.Reason != "defect" {
		return bad("전략은 %d개월마다 한 번만 바꾸기로 했습니다. %s부터 정할 수 있습니다", p.Principles.StrategyIntervalMonths, next.In(korea).Format(time.DateOnly))
	}
	if !in.Confirmed {
		text, err := s.consequences(ctx, c, in.SharePct)
		if err != nil {
			return StrategiesView{}, err
		}
		return StrategiesView{}, fmt.Errorf("%w: %s", ErrNeedsConfirmation, text)
	}
	if err := cool(ctx, s.store, s.now(), "strategy:"+id, &in.SharePct); err != nil {
		return StrategiesView{}, err
	}
	if err := s.add(ctx, s.event(id, domain.StrategyApproved, noteEvent{in.Note, &in.SharePct})); err != nil {
		return StrategiesView{}, err
	}
	return s.settled(ctx)
}

// consequences is what the user should know before approving.
func (s *Strategies) consequences(ctx context.Context, c *course, share decimal.Decimal) (string, error) {
	b, err := s.principles.brokerage(ctx)
	if err != nil {
		return "", err
	}
	hundred := decimal.NewFromInt(100)
	var out []string
	if len(b.missing) > 0 {
		out = append(out, fmt.Sprintf("증권 계좌의 %s%%를 이 전략에 맡깁니다. 계좌 합계를 몰라 금액은 계산하지 못했습니다.", share))
	} else {
		amount := b.total.Mul(share).Div(hundred)
		cost := amount.Mul(c.Card.Spec.CostPct).Div(hundred).Mul(decimal.NewFromInt(2))
		out = append(out, fmt.Sprintf("증권 계좌의 %s%%, 지금 약 %s원을 이 전략에 맡깁니다.", share, commas(amount)),
			fmt.Sprintf("다른 것을 팔아 한꺼번에 옮기면 거래 비용이 약 %s원 들고 양도세가 붙을 수 있습니다. 새로 넣는 돈부터 옮기면 팔 일이 없습니다.", commas(cost)))
	}
	if c.tested.LeftAlone != nil {
		if c.tested.YearsToTell != nil {
			out = append(out, fmt.Sprintf("백테스트에서 앞선 폭의 절반이 진짜라 해도, 성과로 확인하려면 약 %d년이 걸립니다.", *c.tested.YearsToTell))
		} else {
			out = append(out, "백테스트에서 사서 그대로 둔 것보다 수익이 낫지 않았습니다.")
		}
	}
	if c.Card.Reason == "performance" {
		out = append(out, "바꾸는 까닭이 성과라면, 모의 운용 몇 달로는 더 낫다고 판정할 수 없습니다.")
	}
	return strings.Join(append(out, "주문은 하지 않습니다."), " "), nil
}

func commas(d decimal.Decimal) string {
	t := d.Round(0).String()
	for i := len(t) - 3; i > 0; i -= 3 {
		t = t[:i] + "," + t[i:]
	}
	return t
}

func nextDecision(all courses, p domain.Principles) *time.Time {
	if all.lastChoice == nil {
		return nil
	}
	t := all.lastChoice.AddDate(0, p.StrategyIntervalMonths, 0)
	return &t
}

// Revert goes back to the strategy in use before, or to none. It never has to wait.
func (s *Strategies) Revert(ctx context.Context, current, note string) (StrategiesView, error) {
	s.mu.Lock()
	defer s.mu.Unlock()
	all, err := s.read(ctx)
	if err != nil {
		return StrategiesView{}, err
	}
	if current == "" || current != all.used(0) {
		return StrategiesView{}, ErrConflict
	}
	if note = strings.TrimSpace(note); note == "" {
		return StrategiesView{}, fmt.Errorf("%w: 되돌리는 까닭을 적으세요", ErrInvalid)
	}
	if err := s.add(ctx, s.event(current, domain.StrategyReverted, noteEvent{Note: note})); err != nil {
		return StrategiesView{}, err
	}
	return s.settled(ctx)
}

// Drop gives up on a strategy that is not in use. Its record stays.
func (s *Strategies) Drop(ctx context.Context, id, note string) (StrategiesView, error) {
	s.mu.Lock()
	defer s.mu.Unlock()
	if _, _, err := s.in(ctx, id, "registered", "tested", "paper"); err != nil {
		return StrategiesView{}, err
	}
	if note = strings.TrimSpace(note); note == "" {
		return StrategiesView{}, fmt.Errorf("%w: 버리는 까닭을 적으세요", ErrInvalid)
	}
	if err := s.add(ctx, s.event(id, domain.StrategyDropped, noteEvent{Note: note})); err != nil {
		return StrategiesView{}, err
	}
	return s.settled(ctx)
}

// in finds the strategy and refuses it when it is not in one of the states.
func (s *Strategies) in(ctx context.Context, id string, states ...string) (*course, courses, error) {
	all, err := s.read(ctx)
	if err != nil {
		return nil, all, err
	}
	c := all.find(id)
	if c == nil {
		return nil, all, ErrNotFound
	}
	if !slices.Contains(states, c.state) {
		return nil, all, ErrConflict
	}
	return c, all, nil
}

// List reads stored records only.
func (s *Strategies) List(ctx context.Context) (StrategiesView, error) {
	all, err := s.read(ctx)
	if err != nil {
		return StrategiesView{}, err
	}
	p, err := s.principles.Get(ctx)
	if err != nil {
		return StrategiesView{}, err
	}
	v := StrategiesView{Items: []StrategyView{}, Current: all.used(0), Previous: all.used(1), Automation: p.Principles.StrategyAutomation, SatelliteMaxPct: p.Principles.SatelliteMaxPct}
	if next := nextDecision(all, p.Principles); next != nil && s.now().Before(*next) {
		v.NextDecision = next
	}
	for _, c := range all.all {
		x := StrategyView{ID: c.ID, CreatedAt: c.CreatedAt, Card: c.Card, Instruments: c.Instruments, TriedBefore: c.TriedBefore, Tries: c.Tries, State: c.state, Log: c.log}
		if x.Log == nil {
			x.Log = []StrategyNote{}
		}
		if t := c.tested; t != nil {
			x.Test = &StrategyTest{BacktestID: t.BacktestID, At: c.testedAt, Passed: len(t.Failures) == 0, Failures: t.Failures, Strategy: t.Strategy, LeftAlone: t.LeftAlone, YearsToTell: t.YearsToTell, Mock: t.Mock}
			b, err := s.backtests.summary(ctx, t.BacktestID)
			if err != nil {
				return v, err
			}
			x.Test.ConfidencePct = b.ConfidencePct
		}
		if c.paper != nil {
			w, err := s.paperView(ctx, c)
			if err != nil {
				return v, err
			}
			x.Paper = &w
			if c.state == "active" {
				if x.Use, err = s.use(ctx, c, w.Holding, p.Principles); err != nil {
					return v, err
				}
			}
		}
		v.Items = append(v.Items, x)
	}
	return v, nil
}

func (s *Strategies) use(ctx context.Context, c *course, holding []BacktestWeight, p domain.Principles) (*StrategyUse, error) {
	b, err := s.principles.brokerage(ctx)
	if err != nil {
		return nil, err
	}
	u := &StrategyUse{SharePct: c.share, Decision: Decision{State: Allowed}, Lines: []StrategyUseLine{}, Over: c.Card.Spec.TrendMonths > 0 && c.share.GreaterThan(p.SatelliteMaxPct)}
	switch {
	case len(b.missing) > 0:
		u.Decision = Decision{State: Withheld, Reason: strings.Join(b.missing, "\n")}
	case len(b.estimated) > 0:
		u.Decision = Decision{State: Estimated, Reason: strings.Join(b.estimated, "\n")}
	}
	amount := func(pct decimal.Decimal) *decimal.Decimal {
		if u.Decision.State == Withheld {
			return nil
		}
		a := b.total.Mul(pct).Div(decimal.NewFromInt(100)).Round(0)
		return &a
	}
	u.AmountKRW = amount(c.share)
	for _, w := range holding {
		pct := w.Pct.Mul(c.share).Div(decimal.NewFromInt(100))
		u.Lines = append(u.Lines, StrategyUseLine{Asset: w.Asset, Pct: pct.Round(2), AmountKRW: amount(pct)})
	}
	return u, nil
}

// settled tells what there is to tell and returns the list.
func (s *Strategies) settled(ctx context.Context) (StrategiesView, error) {
	v, err := s.List(ctx)
	if err != nil {
		return v, err
	}
	f := findings{}
	for _, x := range v.Items {
		if x.Paper == nil || x.State != "paper" && x.State != "active" {
			continue
		}
		p, name := x.Paper, x.Card.Name
		var wrong []string
		for _, c := range p.Checks {
			if c.State == "bad" {
				wrong = append(wrong, c.Detail)
			}
		}
		f.add("wrong:"+x.ID, len(wrong) > 0, len(wrong) == 0, fmt.Sprintf("전략 '%s'의 모의 운용을 확인하세요: %s", name, strings.Join(wrong, " · ")))
		fell, most := p.DrawdownPct.Neg(), x.Card.MaxDrawdownPct
		f.add("review:"+x.ID, fell.GreaterThan(most), !fell.GreaterThan(most.Mul(nearly)),
			fmt.Sprintf("전략 '%s'이(가) 가장 높았던 때보다 %s%% 내려, 등록할 때 적은 %s%%를 넘었습니다. 계속 쓸지 검토하세요. 자동으로 바꾸지는 않습니다", name, fell, most))
		f.add("ready:"+x.ID, x.State == "paper" && p.Ready, x.State != "paper" || !p.Ready,
			fmt.Sprintf("전략 '%s'의 모의 운용 점검이 끝났습니다. 쓸지 버릴지 정하세요", name))
		if x.State == "active" && len(p.Decisions) > 0 {
			if d := p.Decisions[0]; d.Changed || d.Rebalance {
				what := "비중을 되돌릴 때입니다"
				if d.Changed {
					what = "들고 있을 것이 바뀌었습니다"
				}
				f["hold:"+x.ID+":"+d.Date] = finding{true, fmt.Sprintf("전략 '%s': %s 월말 판단으로 %s → %s. 규칙대로면 다음 거래일 종가에 바꿉니다. 주문은 하지 않습니다", name, d.Date, what, weightsText(d.Weights))}
			}
		}
	}
	return v, s.alerts.settle(ctx, "", domain.AlertStrategy, f)
}

func weightsText(w []BacktestWeight) string {
	var out []string
	for _, x := range w {
		out = append(out, fmt.Sprintf("%s %s%%", backtestAssets[x.Asset].label, x.Pct))
	}
	return strings.Join(out, ", ")
}

func toWeights(w map[domain.BacktestAsset]float64) []BacktestWeight {
	out := []BacktestWeight{}
	for _, a := range domain.BacktestAssets {
		if w[a] > 0 {
			out = append(out, BacktestWeight{Asset: a, Pct: decimal.NewFromFloat(w[a] * 100).Round(2)})
		}
	}
	return out
}

func sameWeights(a, b []BacktestWeight) bool {
	return slices.EqualFunc(a, b, func(x, y BacktestWeight) bool { return x.Asset == y.Asset && x.Pct.Equal(y.Pct) })
}

func missingNames(assets []domain.BacktestAsset) string {
	var out []string
	for _, a := range assets {
		out = append(out, backtestAssets[a].label)
	}
	slices.Sort(out)
	return strings.Join(slices.Compact(out), ", ")
}

func sortedKeys[V any](m map[string]V) []string { return slices.Sorted(maps.Keys(m)) }
