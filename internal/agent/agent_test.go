package agent

import (
	"context"
	"errors"
	"log/slog"
	"path/filepath"
	"regexp"
	"slices"
	"strings"
	"testing"
	"time"

	"github.com/shopspring/decimal"

	"github.com/1ncarnati0n/PBai_backEnd/internal/app"
	"github.com/1ncarnati0n/PBai_backEnd/internal/domain"
	"github.com/1ncarnati0n/PBai_backEnd/internal/marketdata/mock"
	papersmock "github.com/1ncarnati0n/PBai_backEnd/internal/papers/mock"
	"github.com/1ncarnati0n/PBai_backEnd/internal/storage/sqlite"
)

var ctx = context.Background()

func usd(s string) decimal.Decimal { return decimal.RequireFromString(s) }

// scripted plays one reply after another and keeps everything it was sent.
type scripted struct {
	replies  []func(ctx context.Context, in Input) (Reply, error)
	most     decimal.Decimal
	invented bool
	prompt   Prompt
	got      []Input
}

func (m *scripted) Name() string           { return "scripted" }
func (m *scripted) Invented() bool         { return m.invented }
func (m *scripted) Start(p Prompt) Session { m.prompt = p; return m }

func (m *scripted) Ceiling(Input) (decimal.Decimal, error) { return m.most, nil }

func (m *scripted) Next(ctx context.Context, in Input) (Reply, error) {
	m.got = append(m.got, in)
	r := m.replies[0]
	m.replies = m.replies[1:]
	return r(ctx, in)
}

func (m *scripted) sent() string {
	var b strings.Builder
	for _, t := range m.prompt.Past {
		b.WriteString(t.Question + "\n" + t.Answer + "\n")
	}
	for _, in := range m.got {
		b.WriteString(in.Text + "\n")
		for _, r := range in.Results {
			b.WriteString(r.Text + "\n")
		}
	}
	return b.String()
}

func says(text string) func(context.Context, Input) (Reply, error) {
	return func(context.Context, Input) (Reply, error) {
		return Reply{Text: text, Stop: StopDone, Model: "scripted", Usage: Usage{CostUSD: usd("0.01")}}, nil
	}
}

func calls(names ...string) func(context.Context, Input) (Reply, error) {
	return func(context.Context, Input) (Reply, error) {
		r := Reply{Stop: StopTools, Model: "scripted", Usage: Usage{CostUSD: usd("0.01")}}
		for _, n := range names {
			r.Calls = append(r.Calls, Call{ID: n, Name: n, Args: map[string]string{"topic": "currency"}})
		}
		return r, nil
	}
}

func newAgent(t *testing.T, m Model) (*Agent, domain.Account) {
	t.Helper()
	db, _, err := sqlite.Open(ctx, filepath.Join(t.TempDir(), "pbai.db"))
	if err != nil {
		t.Fatal(err)
	}
	t.Cleanup(func() { db.Close() })
	store, err := sqlite.NewStore(ctx, db, "mock")
	if err != nil {
		t.Fatal(err)
	}
	portfolio := app.NewPortfolio(mock.New(), store)
	if err := portfolio.RegisterAccounts(ctx); err != nil {
		t.Fatal(err)
	}
	accounts, err := portfolio.Accounts(ctx)
	if err != nil {
		t.Fatal(err)
	}
	if _, err := portfolio.Capture(ctx, accounts[0].ID); err != nil {
		t.Fatal(err)
	}
	principles := app.NewPrinciples(store, portfolio)
	ledger := app.NewLedger(mock.New(), portfolio, app.NewSecurities(mock.New(), mock.New(), store))
	targets, risk := app.NewTargets(store, portfolio, principles), app.NewRisk(ledger)
	alerts, backtests := app.NewAlerts(store, portfolio, targets, principles, risk), app.NewBacktests(store, mock.New())
	research := app.NewResearch(store, papersmock.New(), backtests, slog.New(slog.DiscardHandler))
	a := New(store, Sources{Research: research, Portfolio: portfolio, Targets: targets, Returns: app.NewReturns(ledger, store), Risk: risk, Principles: principles,
		Alerts: alerts, Strategies: app.NewStrategies(store, backtests, principles, alerts, mock.New()), Backtests: backtests,
		Learning: app.NewLearning(store, portfolio, principles, risk, backtests), Profiles: app.NewProfiles(store)}, m, slog.New(slog.DiscardHandler))
	t.Cleanup(a.Close)
	return a, accounts[0]
}

func ask(t *testing.T, a *Agent, in AskInput) RunView {
	t.Helper()
	v, err := a.Ask(ctx, in)
	if err != nil {
		t.Fatal(err)
	}
	a.idle.Wait()
	if v, err = a.Run(ctx, v.ID); err != nil {
		t.Fatal(err)
	}
	return v
}

// Every tool is read, and nothing that went out holds an amount, the account or the name.
func TestNothingPrivateGoesOut(t *testing.T) {
	var all []string
	for _, x := range tools {
		all = append(all, x.spec.Name)
	}
	m := &scripted{replies: []func(context.Context, Input) (Reply, error){calls(all...), says("총자산은 [[F2]]입니다"), says("네")}}
	a, account := newAgent(t, m)
	loss := usd("7654321")
	essential := usd("2345678")
	p := domain.Principles{MonthlyEssentialKRW: &essential, EmergencyMonths: 6, MaxLossKRW: &loss, CrashPct: usd("50"), SatelliteMaxPct: usd("10"),
		StrategyAutomation: "propose", StrategyIntervalMonths: 6}
	for _, k := range domain.OutsideKinds {
		p.OutsideAccounts = append(p.OutsideAccounts, domain.OutsideAccount{Kind: k, Held: "no"})
	}
	if _, err := a.sources.Principles.Save(ctx, 0, p, true); err != nil {
		t.Fatal(err)
	}
	if _, err := a.sources.Profiles.Save(ctx, 0, domain.Profile{Name: "홍길동", IncomeBand: "unknown"}); err != nil {
		t.Fatal(err)
	}
	v := ask(t, a, AskInput{AccountID: account.ID, Question: "홍길동인데 1,500만 원 넣은 " + account.ProviderRef + " 계좌 어때요?"})
	if v.State != "done" || v.Facts[0].Label != "총자산" && !v.Facts[0].Amount {
		t.Fatalf("%+v", v)
	}
	if v = ask(t, a, AskInput{AccountID: account.ID, ConversationID: v.ConversationID, Question: "그럼요?"}); v.State != "done" || len(m.prompt.Past) != 1 {
		t.Fatalf("%+v %+v", v, m.prompt.Past)
	}

	sent := m.sent()
	portfolio, err := a.sources.Portfolio.Latest(ctx, account.ID)
	if err != nil {
		t.Fatal(err)
	}
	secret := []string{"홍길동", account.ID, account.ProviderRef, account.Masked, "1,500", "7654321", "7,654,321", "2345678",
		portfolio.TotalKRW.Round(0).String(), won(portfolio.TotalKRW)}
	for _, h := range portfolio.Holdings {
		secret = append(secret, h.EvaluationKRW.Round(0).String(), won(h.EvaluationKRW))
	}
	for _, s := range secret {
		if len(s) > 3 && strings.Contains(sent, s) {
			t.Errorf("%q went out", s)
		}
	}
	if found := regexp.MustCompile(`\p{Nd}[\p{Nd},.]*\s*(?:원|만|억|달러)|\p{Nd}{1,3},\p{Nd}{3}|\p{Nd}{6,}`).FindAllString(sent, -1); len(found) > 0 {
		t.Errorf("amounts went out: %q", found)
	}
	for _, r := range m.got[1].Results {
		if r.Failed || strings.TrimSpace(r.Text) == "" {
			t.Errorf("%s: %q", r.CallID, r.Text)
		}
	}
	if !strings.Contains(sent, "| 총자산 | (금액") || !strings.Contains(sent, "비중 | ") || !strings.Contains(sent, "(금액)입니다") {
		t.Errorf("%s", sent)
	}
}

func TestAnswerWithoutEvidenceIsMendedOnceThenRemoved(t *testing.T) {
	m := &scripted{replies: []func(context.Context, Input) (Reply, error){
		calls("get_portfolio"), says("총자산은 98,765,432원"), says("총자산은 [[F1]]"),
		says("총자산은 98,765,432원"), says("그래도 98,765,432원"),
	}}
	a, account := newAgent(t, m)
	v := ask(t, a, AskInput{AccountID: account.ID, Question: "얼마예요?"})
	if v.State != "done" || v.Answer[len(v.Answer)-1].Kind != "fact" || !strings.Contains(m.got[2].Text, "98,765,432원") {
		t.Fatalf("%+v", v)
	}
	if v = ask(t, a, AskInput{AccountID: account.ID, Question: "얼마예요?"}); show(v.Answer) != "그래도 <빠짐>" {
		t.Errorf("%+v", v.Answer)
	}
}

func TestSpendingLimit(t *testing.T) {
	m := &scripted{most: usd("0.6"), replies: []func(context.Context, Input) (Reply, error){
		says("하나"),
		func(context.Context, Input) (Reply, error) { return Reply{}, errors.New("connection lost") },
	}}
	a, account := newAgent(t, m)
	q := AskInput{AccountID: account.ID, Question: "질문"}
	st, err := a.SetLimit(ctx, 0, usd("1"))
	if err != nil || !st.Ready || !st.LimitUSD.Equal(usd("1")) {
		t.Fatalf("%v %+v", err, st)
	}
	if v := ask(t, a, q); v.State != "done" || !v.CostUSD.Equal(usd("0.01")) || !v.CostKnown {
		t.Fatalf("%+v", v)
	}
	// A call that failed may still be billed, so it counts at its most.
	if v := ask(t, a, q); v.State != "failed" || !v.CostUSD.Equal(usd("0.6")) || v.CostKnown {
		t.Fatalf("%+v", v)
	}
	if v := ask(t, a, q); v.State != "stopped" || len(m.got) != 2 { // 0.61 + 0.6 is over
		t.Fatalf("%+v, %d calls", v, len(m.got))
	}
	if st, err = a.SetLimit(ctx, 1, usd("0.5")); err != nil || st.Ready || st.Reason == "" {
		t.Fatalf("%v %+v", err, st)
	}
	if _, err := a.Ask(ctx, q); !errors.Is(err, app.ErrConflict) || !strings.Contains(err.Error(), "한도") {
		t.Errorf("%v", err)
	}
	if _, err := a.SetLimit(ctx, 1, usd("5")); !errors.Is(err, app.ErrConflict) {
		t.Errorf("%v", err)
	}
	// Next month, in Korea, starts at nothing.
	now := time.Now().In(korea)
	a.now = func() time.Time { return time.Date(now.Year(), now.Month()+1, 1, 0, 0, 1, 0, korea) }
	if st, err = a.Status(ctx); err != nil || !st.Ready || !st.SpentUSD.IsZero() {
		t.Errorf("%v %+v", err, st)
	}
}

func TestOneRunAtATimeAndCancel(t *testing.T) {
	started := make(chan struct{})
	m := &scripted{replies: []func(context.Context, Input) (Reply, error){func(ctx context.Context, _ Input) (Reply, error) {
		close(started)
		<-ctx.Done()
		return Reply{}, ctx.Err()
	}}}
	a, account := newAgent(t, m)
	request, done := context.WithCancel(ctx)
	v, err := a.Ask(request, AskInput{AccountID: account.ID, Question: "질문"})
	if err != nil || v.State != "running" {
		t.Fatalf("%v %+v", err, v)
	}
	done() // the browser leaving does not stop it
	<-started
	if _, err := a.Ask(ctx, AskInput{AccountID: account.ID, Question: "또"}); !errors.Is(err, app.ErrConflict) {
		t.Errorf("%v", err)
	}
	if _, err := a.Cancel(ctx, v.ID); err != nil {
		t.Fatal(err)
	}
	a.idle.Wait()
	if v, err = a.Run(ctx, v.ID); err != nil || v.State != "cancelled" {
		t.Errorf("%v %+v", err, v)
	}
}

func TestAskRefusals(t *testing.T) {
	a, account := newAgent(t, nil)
	if st, err := a.Status(ctx); err != nil || st.Ready || !strings.Contains(st.Reason, "PBAI_ANTHROPIC_API_KEY") {
		t.Errorf("%v %+v", err, st)
	}
	if _, err := a.Ask(ctx, AskInput{AccountID: account.ID, Question: "질문"}); !errors.Is(err, app.ErrConflict) {
		t.Errorf("%v", err)
	}
	a.model = &scripted{}
	for _, in := range []AskInput{{AccountID: "x", Question: "질문"}, {AccountID: account.ID, Question: "질문", ConversationID: "x"}, {AccountID: account.ID, Question: "질문", Topic: "x"}} {
		if _, err := a.Ask(ctx, in); !errors.Is(err, app.ErrNotFound) {
			t.Errorf("%+v: %v", in, err)
		}
	}
	if _, err := a.Ask(ctx, AskInput{AccountID: account.ID, Question: " "}); !errors.Is(err, app.ErrInvalid) {
		t.Errorf("%v", err)
	}
	// A run whose end was never stored: the server went down.
	if err := a.store.AddAgentRun(ctx, domain.AgentRun{ID: "r", ConversationID: "r", AccountID: account.ID, StartedAt: time.Now(), Question: "질문"}); err != nil {
		t.Fatal(err)
	}
	if v, err := a.Run(ctx, "r"); err != nil || v.State != "interrupted" {
		t.Errorf("%v %+v", err, v)
	}
}

func TestLessonQuestionGoesAlongAndCountsAsHelp(t *testing.T) {
	m := &scripted{replies: []func(context.Context, Input) (Reply, error){calls("get_lesson"), says("먼저 바탕을 생각해 보세요")}}
	a, account := newAgent(t, m)
	if v := ask(t, a, AskInput{AccountID: account.ID, Question: "힌트요", Topic: "currency"}); v.State != "done" || v.Topic != "currency" {
		t.Fatalf("%+v", v)
	}
	l, err := a.sources.Learning.Get(ctx, account.ID, "currency")
	if err != nil || !l.Helped || !strings.Contains(m.got[0].Text, l.Question.Prompt) {
		t.Errorf("%v %+v %q", err, l, m.got[0].Text)
	}
}

func TestToolsOnlyTakeWhatTheyList(t *testing.T) {
	a, account := newAgent(t, nil)
	for _, c := range []Call{{Name: "place_order"}, {Name: "get_lesson", Args: map[string]string{"topic": "x"}}, {Name: "get_lesson"}} {
		if _, text, failed := use(ctx, a.sources, account.ID, c, newFacts()); !failed {
			t.Errorf("%+v: %s", c, text)
		}
	}
	for _, x := range specs() {
		if !strings.HasPrefix(x.Name, "get_") || slices.Contains([]string{""}, x.Description) {
			t.Errorf("%+v", x)
		}
	}
}
