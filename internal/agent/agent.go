// Package agent answers questions about the account and teaches with it. A
// model picks read-only tools and writes the words; every figure in an answer
// is the server's own, and each month's spending has a limit.
package agent

import (
	"context"
	"encoding/json"
	"errors"
	"fmt"
	"log/slog"
	"strings"
	"sync"
	"time"

	"github.com/google/uuid"
	"github.com/shopspring/decimal"

	"github.com/1ncarnati0n/PBai_backEnd/internal/app"
	"github.com/1ncarnati0n/PBai_backEnd/internal/domain"
)

const (
	maxCalls    = 8 // of the model, for one question
	maxPast     = 6 // earlier questions sent along
	maxRuns     = 50
	runTimeout  = 5 * time.Minute
	maxQuestion = 2000 // characters
)

var defaultLimit = decimal.NewFromInt(10) // dollars a month

type Store interface {
	AddAgentRun(ctx context.Context, r domain.AgentRun) error
	AgentRun(ctx context.Context, id string) (domain.AgentRun, error)
	AgentRuns(ctx context.Context, limit int) ([]domain.AgentRun, error)             // newest first
	ConversationRuns(ctx context.Context, id string) ([]domain.AgentRun, error)      // oldest first
	AddAgentEvent(ctx context.Context, e domain.AgentEvent) error                    //
	AgentEvents(ctx context.Context, runID string) ([]domain.AgentEvent, error)      // oldest first
	AgentPayments(ctx context.Context, since time.Time) ([]domain.AgentEvent, error) // calls and their costs, oldest first
	AddAgentSettings(ctx context.Context, s domain.AgentSettings) error
	AgentSettings(ctx context.Context) (domain.AgentSettings, error)
}

type StatusView struct {
	Ready    bool            `json:"ready" doc:"A question can be asked now"`
	Reason   string          `json:"reason" doc:"Why not; empty when ready"`
	Model    string          `json:"model" doc:"Empty when none is set up"`
	Invented bool            `json:"invented" doc:"Answers are made up and cost nothing"`
	Version  int64           `json:"version" doc:"Of the settings; 0 before the first save"`
	LimitUSD decimal.Decimal `json:"limitUsd" doc:"For a calendar month, Korean time"`
	SpentUSD decimal.Decimal `json:"spentUsd" doc:"This month. A call whose cost never came back counts as the most it could cost"`
	Running  string          `json:"running" doc:"Id of the run under way; empty for none"`
}

type RunsView struct {
	Items []RunView `json:"items" doc:"Newest first; at most 50"`
}

type RunView struct {
	ID             string          `json:"id"`
	ConversationID string          `json:"conversationId"`
	AccountID      string          `json:"accountId"`
	Topic          string          `json:"topic" doc:"The lesson it was about; may be empty"`
	StartedAt      time.Time       `json:"startedAt"`
	Question       string          `json:"question"`
	State          string          `json:"state" enum:"running,done,failed,stopped,cancelled,interrupted" doc:"stopped: by the spending limit. interrupted: the server went down"`
	Reason         string          `json:"reason" doc:"Why there is no answer; empty otherwise"`
	Answer         []Segment       `json:"answer"`
	Facts          []Fact          `json:"facts" doc:"The figures the answer cites"`
	Steps          []Step          `json:"steps" doc:"What was handed to the model, in order"`
	Model          string          `json:"model" doc:"Who answered"`
	CostUSD        decimal.Decimal `json:"costUsd"`
	CostKnown      bool            `json:"costKnown" doc:"False when a call's cost never came back and its most is counted"`
}

type Step struct {
	At    time.Time `json:"at"`
	Label string    `json:"label"`
	Text  string    `json:"text" doc:"As it was sent"`
}

type AskInput struct {
	AccountID      string `json:"accountId" minLength:"1"`
	ConversationID string `json:"conversationId" maxLength:"64" doc:"Of an earlier run, to go on from it; empty starts anew"`
	Question       string `json:"question" minLength:"1" maxLength:"2000"`
	Topic          string `json:"topic" maxLength:"40" doc:"The lesson the user is on; its question goes along so that the agent can give a hint. May be empty"`
}

// Bodies of the events.
type (
	sentBody struct {
		Label string `json:"label"`
		Text  string `json:"text"`
	}
	callBody struct {
		Model      string          `json:"model"`
		CeilingUSD decimal.Decimal `json:"ceilingUsd"`
	}
	usedBody struct {
		Call  string `json:"call"` // the event of the call
		Model string `json:"model"`
		Usage
	}
	endBody struct {
		State  string    `json:"state"`
		Reason string    `json:"reason"`
		Answer []Segment `json:"answer"`
		Facts  []Fact    `json:"facts"`
	}
)

type Agent struct {
	store   Store
	sources Sources
	model   Model // nil: not set up
	log     *slog.Logger
	now     func() time.Time

	mu      sync.Mutex
	running string // id of the one run under way, so that two cannot both pass the limit
	cancel  context.CancelFunc
	idle    sync.WaitGroup
}

func New(s Store, from Sources, m Model, log *slog.Logger) *Agent {
	return &Agent{store: s, sources: from, model: m, log: log, now: time.Now}
}

func newID() string { return uuid.Must(uuid.NewV7()).String() }

// busy is a conflict that says so in its own words.
type busy struct{ text string }

func (e busy) Error() string { return e.text }
func (busy) Unwrap() error   { return app.ErrConflict }

func (a *Agent) Status(ctx context.Context) (StatusView, error) {
	v := StatusView{}
	set, err := a.settings(ctx)
	if err != nil {
		return v, err
	}
	v.Version, v.LimitUSD = set.Version, set.MonthlyLimitUSD
	if v.SpentUSD, err = a.spent(ctx); err != nil {
		return v, err
	}
	a.mu.Lock()
	v.Running = a.running
	a.mu.Unlock()
	if a.model != nil {
		v.Model, v.Invented = a.model.Name(), a.model.Invented()
	}
	switch {
	case a.model == nil:
		v.Reason = "AI가 연결되지 않았습니다. 서버의 .env에 PBAI_ANTHROPIC_API_KEY를 넣고 다시 켜세요"
	case v.SpentUSD.GreaterThanOrEqual(v.LimitUSD) && !v.Invented:
		v.Reason = limitText(v.LimitUSD)
	case v.Running != "":
		v.Reason = "다른 질문에 답하는 중입니다"
	}
	v.Ready = v.Reason == ""
	return v, nil
}

func limitText(limit decimal.Decimal) string {
	return fmt.Sprintf("이번 달 비용 한도 %s달러에 닿아 멈췄습니다. 다음 달에 다시 되고, 한도는 설정에서 바꿀 수 있습니다", limit)
}

func (a *Agent) settings(ctx context.Context) (domain.AgentSettings, error) {
	s, err := a.store.AgentSettings(ctx)
	if errors.Is(err, domain.ErrNotFound) {
		return domain.AgentSettings{MonthlyLimitUSD: defaultLimit}, nil
	}
	return s, err
}

// SetLimit saves a new version on top of base.
func (a *Agent) SetLimit(ctx context.Context, base int64, limit decimal.Decimal) (StatusView, error) {
	if limit.IsNegative() || limit.GreaterThan(decimal.NewFromInt(1000)) {
		return StatusView{}, fmt.Errorf("%w: 한도는 0달러에서 1000달러까지입니다", app.ErrInvalid)
	}
	now, err := a.settings(ctx)
	if err != nil {
		return StatusView{}, err
	}
	if now.Version != base {
		return StatusView{}, app.ErrConflict
	}
	if err := a.store.AddAgentSettings(ctx, domain.AgentSettings{Version: base + 1, SavedAt: a.now(), MonthlyLimitUSD: limit.Round(2)}); err != nil {
		return StatusView{}, err
	}
	return a.Status(ctx)
}

// spent is this month's bill at its highest: a call counts in full until its cost is known.
func (a *Agent) spent(ctx context.Context) (decimal.Decimal, error) {
	t := a.now().In(korea)
	events, err := a.store.AgentPayments(ctx, time.Date(t.Year(), t.Month(), 1, 0, 0, 0, 0, korea))
	if err != nil {
		return decimal.Zero, err
	}
	sum, _, err := bill(events)
	return sum, err
}

// bill adds up calls. known is false when the cost of one never came back.
func bill(events []domain.AgentEvent) (sum decimal.Decimal, known bool, err error) {
	open := map[string]decimal.Decimal{}
	for _, e := range events {
		switch e.Kind {
		case domain.AgentCall:
			var b callBody
			if err := json.Unmarshal([]byte(e.Body), &b); err != nil {
				return sum, false, fmt.Errorf("agent event %s: %w", e.ID, err)
			}
			open[e.ID] = b.CeilingUSD
		case domain.AgentUsed:
			var b usedBody
			if err := json.Unmarshal([]byte(e.Body), &b); err != nil {
				return sum, false, fmt.Errorf("agent event %s: %w", e.ID, err)
			}
			if _, ok := open[b.Call]; ok { // else the call was made last month and counted there
				delete(open, b.Call)
				sum = sum.Add(b.CostUSD)
			}
		}
	}
	for _, most := range open {
		sum = sum.Add(most)
	}
	return sum, len(open) == 0, nil
}

func (a *Agent) Runs(ctx context.Context) (RunsView, error) {
	runs, err := a.store.AgentRuns(ctx, maxRuns)
	if err != nil {
		return RunsView{}, err
	}
	v := RunsView{Items: []RunView{}}
	for _, r := range runs {
		x, err := a.view(ctx, r)
		if err != nil {
			return RunsView{}, err
		}
		v.Items = append(v.Items, x)
	}
	return v, nil
}

func (a *Agent) Run(ctx context.Context, id string) (RunView, error) {
	r, err := a.store.AgentRun(ctx, id)
	if err != nil {
		return RunView{}, err
	}
	return a.view(ctx, r)
}

func (a *Agent) view(ctx context.Context, r domain.AgentRun) (RunView, error) {
	// Read first: a run that ends in between is then seen as running, not as interrupted.
	a.mu.Lock()
	running := a.running == r.ID
	a.mu.Unlock()
	events, err := a.store.AgentEvents(ctx, r.ID)
	if err != nil {
		return RunView{}, err
	}
	v := RunView{ID: r.ID, ConversationID: r.ConversationID, AccountID: r.AccountID, Topic: r.Topic, StartedAt: r.StartedAt, Question: r.Question,
		State: "interrupted", Reason: "서버가 꺼져 답을 마치지 못했습니다", Answer: []Segment{}, Facts: []Fact{}, Steps: []Step{}}
	if running {
		v.State, v.Reason = "running", ""
	}
	for _, e := range events {
		var err error
		switch e.Kind {
		case domain.AgentSent, domain.AgentTool:
			var b sentBody
			err = json.Unmarshal([]byte(e.Body), &b)
			v.Steps = append(v.Steps, Step{e.At, b.Label, b.Text})
		case domain.AgentUsed:
			var b usedBody
			err = json.Unmarshal([]byte(e.Body), &b)
			v.Model = b.Model
		case domain.AgentEnded:
			var b endBody
			err = json.Unmarshal([]byte(e.Body), &b)
			v.State, v.Reason = b.State, b.Reason
			if b.Answer != nil {
				v.Answer, v.Facts = b.Answer, b.Facts
			}
		}
		if err != nil {
			return v, fmt.Errorf("agent event %s: %w", e.ID, err)
		}
	}
	v.CostUSD, v.CostKnown, err = bill(events)
	return v, err
}

// Ask starts a run and returns at once; Run tells how it goes.
func (a *Agent) Ask(ctx context.Context, in AskInput) (RunView, error) {
	in.Question = strings.TrimSpace(in.Question)
	if in.Question == "" || len([]rune(in.Question)) > maxQuestion {
		return RunView{}, fmt.Errorf("%w: 질문은 1자에서 %d자까지입니다", app.ErrInvalid, maxQuestion)
	}
	accounts, err := a.sources.Portfolio.Accounts(ctx)
	if err != nil {
		return RunView{}, err
	}
	found := false
	for _, x := range accounts {
		found = found || x.ID == in.AccountID
	}
	if !found {
		return RunView{}, app.ErrNotFound
	}
	st, err := a.Status(ctx)
	if err != nil {
		return RunView{}, err
	}
	if !st.Ready {
		return RunView{}, busy{st.Reason}
	}

	run := domain.AgentRun{ID: newID(), ConversationID: in.ConversationID, AccountID: in.AccountID, Topic: in.Topic, StartedAt: a.now(), Question: in.Question}
	var past []Turn
	if run.ConversationID == "" {
		run.ConversationID = run.ID
	} else if past, err = a.past(ctx, run.ConversationID, in.AccountID); err != nil {
		return RunView{}, err
	}
	f := newFacts()
	text, err := a.compose(ctx, in, f)
	if err != nil {
		return RunView{}, err
	}

	return a.start(ctx, run, func(ctx context.Context) endBody {
		if in.Topic != "" {
			if err := a.sources.Learning.Asked(ctx, in.Topic); err != nil {
				a.log.Error("could not note the question on a lesson", "err", err)
			}
		}
		return a.answer(ctx, run, past, text, f)
	})
}

// start runs work after the request is over, one at a time, and keeps its end.
func (a *Agent) start(ctx context.Context, run domain.AgentRun, work func(context.Context) endBody) (RunView, error) {
	a.mu.Lock()
	if a.running != "" {
		a.mu.Unlock()
		return RunView{}, busy{"다른 질문에 답하는 중입니다"}
	}
	a.running = run.ID
	background, cancel := context.WithTimeout(context.WithoutCancel(ctx), runTimeout)
	a.cancel = cancel
	a.idle.Add(1)
	a.mu.Unlock()
	release := func() {
		cancel()
		a.mu.Lock()
		a.running, a.cancel = "", nil
		a.mu.Unlock()
		a.idle.Done()
	}
	if err := a.store.AddAgentRun(ctx, run); err != nil {
		release()
		return RunView{}, err
	}
	go func() {
		defer release()
		end := work(background)
		if end.State != "done" && background.Err() != nil {
			end = endBody{State: "cancelled", Reason: "멈췄습니다"}
			if errors.Is(background.Err(), context.DeadlineExceeded) {
				end = endBody{State: "failed", Reason: "너무 오래 걸려 멈췄습니다"}
			}
		}
		if err := a.add(context.WithoutCancel(background), run.ID, domain.AgentEnded, end); err != nil {
			a.log.Error("could not store an answer", "run", run.ID, "err", err)
		}
	}()
	return a.view(ctx, run)
}

// Cancel stops the run if it is under way.
func (a *Agent) Cancel(ctx context.Context, id string) (RunView, error) {
	a.mu.Lock()
	if a.running == id && a.cancel != nil {
		a.cancel()
	}
	a.mu.Unlock()
	return a.Run(ctx, id)
}

// Close stops the run under way and waits until its end is stored.
func (a *Agent) Close() {
	a.mu.Lock()
	if a.cancel != nil {
		a.cancel()
	}
	a.mu.Unlock()
	a.idle.Wait()
}

func (a *Agent) add(ctx context.Context, runID string, kind domain.AgentEventKind, body any) error {
	_, err := a.addID(ctx, runID, kind, body)
	return err
}

func (a *Agent) addID(ctx context.Context, runID string, kind domain.AgentEventKind, body any) (string, error) {
	text, err := json.Marshal(body)
	if err != nil {
		return "", err
	}
	e := domain.AgentEvent{ID: newID(), RunID: runID, At: a.now(), Kind: kind, Body: string(text)}
	return e.ID, a.store.AddAgentEvent(ctx, e)
}

// past is the conversation so far, without amounts.
func (a *Agent) past(ctx context.Context, id, accountID string) ([]Turn, error) {
	runs, err := a.store.ConversationRuns(ctx, id)
	if err != nil {
		return nil, err
	}
	if len(runs) == 0 || runs[0].AccountID != accountID {
		return nil, app.ErrNotFound
	}
	name, err := a.name(ctx)
	if err != nil {
		return nil, err
	}
	var out []Turn
	for _, r := range runs {
		v, err := a.view(ctx, r)
		if err != nil {
			return nil, err
		}
		if v.State == "done" {
			// Its amounts have no fact in this run, so their marks mean nothing here.
			q := bracketRE.ReplaceAllString(newFacts().clean(r.Question, name), "(금액)")
			out = append(out, Turn{q, plainText(v.Answer, v.Facts)})
		}
	}
	return out[max(0, len(out)-maxPast):], nil
}

func (a *Agent) name(ctx context.Context) (string, error) {
	p, err := a.sources.Profiles.Get(ctx)
	return p.Profile.Name, err
}

// compose is the text sent for a question: cleaned, with the lesson's question when there is one.
func (a *Agent) compose(ctx context.Context, in AskInput, f *facts) (string, error) {
	name, err := a.name(ctx)
	if err != nil {
		return "", err
	}
	text := f.clean(in.Question, name)
	if in.Topic != "" {
		l, err := a.sources.Learning.Get(ctx, in.AccountID, in.Topic)
		if err != nil {
			return "", err
		}
		f.allow(l.Question.Prompt)
		text = fmt.Sprintf("(배우기 주제 %s '%s'. 푸는 문제: %s)\n\n%s", l.ID, l.Title, l.Question.Prompt, text)
	}
	return fmt.Sprintf("(오늘은 %s입니다)\n%s", a.now().In(korea).Format(time.DateOnly), text), nil
}

var (
	errLimit  = errors.New("limit")
	errRecord = errors.New("could not record")
)

// answer runs the exchange to its end.
func (a *Agent) answer(ctx context.Context, run domain.AgentRun, past []Turn, text string, f *facts) endBody {
	session := a.model.Start(Prompt{System: system, Tools: specs(), Past: past})
	for _, t := range past {
		if a.add(ctx, run.ID, domain.AgentSent, sentBody{"이전 대화", t.Question + "\n\n" + t.Answer}) != nil {
			return fail("기록하지 못해 멈췄습니다")
		}
	}
	if a.add(ctx, run.ID, domain.AgentSent, sentBody{"질문", text}) != nil {
		return fail("기록하지 못해 멈췄습니다")
	}
	in := Input{Text: text}
	var draft *endBody // an answer with figures removed, if a second try does not come
	for range maxCalls {
		reply, err := a.call(ctx, run.ID, session, in)
		if err != nil && draft != nil {
			return *draft
		}
		if err != nil {
			return a.failed(ctx, run.ID, err)
		}
		switch reply.Stop {
		case StopTools:
			in = Input{}
			for _, c := range reply.Calls {
				label, text, failed := use(ctx, a.sources, run.AccountID, c, f)
				if a.add(ctx, run.ID, domain.AgentTool, sentBody{label, text}) != nil {
					return fail("기록하지 못해 멈췄습니다")
				}
				in.Results = append(in.Results, ToolResult{CallID: c.ID, Text: text, Failed: failed})
			}
		case StopDone:
			if strings.TrimSpace(reply.Text) == "" {
				return fail("빈 답이 왔습니다. 다시 물어보세요")
			}
			segments, removed := f.check(strings.TrimSpace(reply.Text))
			end := endBody{State: "done", Answer: segments, Facts: f.cited(segments)}
			if len(removed) == 0 || draft != nil {
				return end
			}
			// Told what is wrong, a model can mend it; asked only to think again, it mostly cannot.
			draft = &end
			fix := "서버 검사: 근거 번호가 없는 숫자가 있어 사용자에게 보일 수 없습니다: " + strings.Join(removed, ", ") +
				". 도구가 준 숫자는 [[번호]]로, 지어낸 예시는 [[예:값]]으로 바꾸고, 근거가 없는 숫자는 빼서 답 전체를 다시 쓰세요. 이 검사는 답에 적지 마세요."
			if a.add(ctx, run.ID, domain.AgentSent, sentBody{"다시 쓰기 요청", fix}) != nil {
				return end
			}
			in = Input{Text: fix}
		default:
			return a.unfinished(run.ID, reply)
		}
	}
	if draft != nil {
		return *draft
	}
	return fail("자료를 너무 많이 찾아 멈췄습니다. 질문을 좁혀 보세요")
}

func fail(reason string) endBody { return endBody{State: "failed", Reason: reason} }

func (a *Agent) failed(ctx context.Context, runID string, err error) endBody {
	switch {
	case errors.Is(err, errLimit):
		set, _ := a.settings(ctx)
		return endBody{State: "stopped", Reason: fmt.Sprintf("다음 호출이 이번 달 비용 한도 %s달러를 넘을 수 있어 멈췄습니다", set.MonthlyLimitUSD)}
	case errors.Is(err, errRecord):
		return fail("비용을 기록하지 못해 멈췄습니다")
	}
	a.log.Error("model call failed", "run", runID, "err", err)
	return fail("AI를 부르지 못했습니다. 잠시 뒤 다시 해 보세요")
}

// unfinished says why a reply is no answer.
func (a *Agent) unfinished(runID string, r Reply) endBody {
	switch r.Stop {
	case StopRefused:
		return fail("AI가 이 질문에는 답하지 않았습니다. 다르게 물어보세요")
	case StopLength:
		return fail("답이 너무 길어 끊겼습니다. 다시 하거나 질문을 나눠 보세요")
	}
	a.log.Error("model stopped early", "run", runID, "detail", r.Detail)
	return fail("AI가 답을 마치지 못했습니다. 다시 해 보세요")
}

// call makes one call if the month can bear the most it could cost, and
// records that before the call and the cost after it.
func (a *Agent) call(ctx context.Context, runID string, s Session, in Input) (Reply, error) {
	most, err := s.Ceiling(in)
	if err != nil {
		return Reply{}, err
	}
	set, err := a.settings(ctx)
	if err != nil {
		return Reply{}, errors.Join(errRecord, err)
	}
	spent, err := a.spent(ctx)
	if err != nil {
		return Reply{}, errors.Join(errRecord, err)
	}
	if spent.Add(most).GreaterThan(set.MonthlyLimitUSD) && !a.model.Invented() {
		return Reply{}, errLimit
	}
	id, err := a.addID(ctx, runID, domain.AgentCall, callBody{a.model.Name(), most})
	if err != nil {
		return Reply{}, errors.Join(errRecord, err)
	}
	reply, err := s.Next(ctx, in)
	if err != nil {
		return Reply{}, err
	}
	if err := a.add(context.WithoutCancel(ctx), runID, domain.AgentUsed, usedBody{id, reply.Model, reply.Usage}); err != nil {
		return Reply{}, errors.Join(errRecord, err)
	}
	return reply, nil
}

func (f *facts) cited(answer []Segment) []Fact {
	out, seen := []Fact{}, map[string]bool{}
	for _, s := range answer {
		if x, ok := f.get(s.Fact); ok && !seen[x.ID] {
			seen[x.ID] = true
			out = append(out, x)
		}
	}
	return out
}
