package app

import (
	"context"
	"encoding/json"
	"errors"
	"fmt"
	"slices"
	"strconv"
	"strings"
	"time"

	"github.com/google/uuid"
	"github.com/shopspring/decimal"

	"github.com/1ncarnati0n/PBai_backEnd/internal/domain"
)

// When a lesson comes back, and when it counts as known. Practice without help,
// spread over days, is well supported; these particular numbers are not, and
// wait for the user's own record to settle them.
const (
	daysToKnow  = 2 // right without help, on this many days
	againSoon   = 1 // days, after a wrong or helped answer
	againLater  = 7
	againSeldom = 30 // once known
)

type LearningStore interface {
	AddLearningEvent(ctx context.Context, e domain.LearningEvent) error
	LearningEvents(ctx context.Context) ([]domain.LearningEvent, error) // oldest first
}

type LearningView struct {
	Topics []LessonStanding `json:"topics"`
}

type LessonStanding struct {
	ID        string `json:"id"`
	Title     string `json:"title"`
	Why       string `json:"why" doc:"What knowing it is good for"`
	State     string `json:"state" enum:"new,learning,known" doc:"known: answered right without help on enough separate days, and the last time too"`
	Answers   int    `json:"answers"`
	RightDays int    `json:"rightDays" doc:"Days on which it was answered right without help"`
	DaysNeed  int    `json:"daysNeeded" doc:"rightDays that make it known"`
	Due       bool   `json:"due" doc:"Time to try it again"`
	NextDate  string `json:"nextDate" doc:"Korean day to try it again; empty when new"`
}

type LessonView struct {
	LessonStanding
	Question LessonQuestion `json:"question"`
	Helped   bool           `json:"helped" doc:"The explanation, the agent or an answer was seen today, so an answer now is practice"`
	Text     string         `json:"text" doc:"The explanation, in paragraphs; empty until it was opened today"`
	Result   *LessonResult  `json:"result,omitempty" doc:"Only right after an answer"`
}

type LessonQuestion struct {
	Key     string   `json:"key" doc:"Send it back with the answer"`
	Prompt  string   `json:"prompt"`
	Choices []string `json:"choices"`
	Basis   string   `json:"basis" doc:"Where its figures come from"`
	Own     bool     `json:"own" doc:"The figures are the account's"`
}

type LessonResult struct {
	Prompt  string `json:"prompt" doc:"The question that was answered"`
	Right   bool   `json:"right"`
	Chosen  string `json:"chosen"`
	Answer  string `json:"answer"`
	Working string `json:"working"`
	Helped  bool   `json:"helped" doc:"It does not count towards knowing it"`
}

// lessonAnswer is the body of an answered event.
type lessonAnswer struct {
	Key    string `json:"key"`
	Prompt string `json:"prompt"`
	Chosen string `json:"chosen"`
	Answer string `json:"answer"`
	Right  bool   `json:"right"`
	Helped bool   `json:"helped"`
}

// Learning teaches with the user's own figures and keeps what came of it. The
// server marks the answers; the agent only talks about them.
type Learning struct {
	store      LearningStore
	portfolio  *Portfolio
	principles *Principles
	risk       *Risk
	backtests  *Backtests
	now        func() time.Time
	newID      func() string
}

func NewLearning(s LearningStore, p *Portfolio, r *Principles, k *Risk, b *Backtests) *Learning {
	return &Learning{store: s, portfolio: p, principles: r, risk: k, backtests: b,
		now: time.Now, newID: func() string { return uuid.Must(uuid.NewV7()).String() }}
}

func (s *Learning) List(ctx context.Context) (LearningView, error) {
	events, err := s.store.LearningEvents(ctx)
	if err != nil {
		return LearningView{}, err
	}
	v := LearningView{Topics: []LessonStanding{}}
	for _, l := range lessons {
		x, err := s.standing(l, events)
		if err != nil {
			return LearningView{}, err
		}
		v.Topics = append(v.Topics, x)
	}
	return v, nil
}

// Get asks the lesson's question. It records nothing.
func (s *Learning) Get(ctx context.Context, accountID, id string) (LessonView, error) {
	l, err := findLesson(id)
	if err != nil {
		return LessonView{}, err
	}
	events, err := s.store.LearningEvents(ctx)
	if err != nil {
		return LessonView{}, err
	}
	v := LessonView{}
	if v.LessonStanding, err = s.standing(l, events); err != nil {
		return v, err
	}
	for _, e := range s.today(id, events) {
		v.Helped = true
		if e.Kind == domain.LearningRead {
			v.Text = l.text
		}
	}
	v.Question, err = s.ask(ctx, l, accountID, v.Answers)
	return v, err
}

// Read opens the explanation, which makes today's answers practice.
func (s *Learning) Read(ctx context.Context, accountID, id string) (LessonView, error) {
	if err := s.record(ctx, id, domain.LearningRead, ""); err != nil {
		return LessonView{}, err
	}
	return s.Get(ctx, accountID, id)
}

// Asked notes that the agent was asked about the lesson.
func (s *Learning) Asked(ctx context.Context, id string) error {
	return s.record(ctx, id, domain.LearningAsked, "")
}

// Answer marks choice, an index into the choices of the question with that key.
func (s *Learning) Answer(ctx context.Context, accountID, id, key string, choice int) (LessonView, error) {
	l, err := findLesson(id)
	if err != nil {
		return LessonView{}, err
	}
	x, ok := parseKey(key, len(l.examples[0]))
	if !ok {
		return LessonView{}, fmt.Errorf("%w: 문제를 다시 받으세요", ErrInvalid)
	}
	q, right, ok := build(l, x)
	if !ok || choice < 0 || choice >= len(q.choices) {
		return LessonView{}, fmt.Errorf("%w: 문제를 다시 받으세요", ErrInvalid)
	}
	events, err := s.store.LearningEvents(ctx)
	if err != nil {
		return LessonView{}, err
	}
	r := LessonResult{Prompt: q.prompt, Right: choice == right, Chosen: percent(q.choices[choice]), Answer: percent(q.choices[right]), Working: q.working, Helped: len(s.today(id, events)) > 0}
	body, err := json.Marshal(lessonAnswer{key, r.Prompt, r.Chosen, r.Answer, r.Right, r.Helped})
	if err != nil {
		return LessonView{}, err
	}
	if err := s.record(ctx, id, domain.LearningAnswered, string(body)); err != nil {
		return LessonView{}, err
	}
	v, err := s.Get(ctx, accountID, id)
	v.Result = &r
	return v, err
}

// Explanation is the checked text of a lesson, for the agent to teach from.
func (s *Learning) Explanation(id string) (title, text string, err error) {
	l, err := findLesson(id)
	return l.title, l.text, err
}

// LessonIDs lists every lesson.
func LessonIDs() []string {
	out := make([]string, len(lessons))
	for i, l := range lessons {
		out[i] = l.id
	}
	return out
}

func findLesson(id string) (lesson, error) {
	if i := slices.IndexFunc(lessons, func(l lesson) bool { return l.id == id }); i >= 0 {
		return lessons[i], nil
	}
	return lesson{}, ErrNotFound
}

func (s *Learning) record(ctx context.Context, id string, kind domain.LearningEventKind, body string) error {
	if _, err := findLesson(id); err != nil {
		return err
	}
	return s.store.AddLearningEvent(ctx, domain.LearningEvent{ID: s.newID(), Topic: id, At: s.now(), Kind: kind, Body: body})
}

func (s *Learning) today(id string, events []domain.LearningEvent) []domain.LearningEvent {
	day := s.now().In(korea).Format(time.DateOnly)
	var out []domain.LearningEvent
	for _, e := range events {
		if e.Topic == id && e.At.In(korea).Format(time.DateOnly) == day {
			out = append(out, e)
		}
	}
	return out
}

func (s *Learning) standing(l lesson, events []domain.LearningEvent) (LessonStanding, error) {
	v := LessonStanding{ID: l.id, Title: l.title, Why: l.why, State: "new", DaysNeed: daysToKnow}
	days := map[string]bool{}
	var last time.Time
	wait, rightLast := againSoon, false
	for _, e := range events {
		if e.Topic != l.id {
			continue
		}
		v.State, last = "learning", e.At
		if e.Kind != domain.LearningAnswered {
			if v.Answers == 0 {
				wait = againSoon
			}
			continue
		}
		var a lessonAnswer
		if err := json.Unmarshal([]byte(e.Body), &a); err != nil {
			return v, fmt.Errorf("learning event %s: %w", e.ID, err)
		}
		v.Answers++
		switch {
		case !a.Right:
			wait, rightLast = againSoon, false
		case a.Helped: // practice says nothing either way
			wait = againSoon
		default:
			days[e.At.In(korea).Format(time.DateOnly)] = true
			wait, rightLast = againLater, true
		}
	}
	v.RightDays = len(days)
	if v.State == "new" {
		return v, nil
	}
	if v.RightDays >= daysToKnow && rightLast {
		v.State, wait = "known", againSeldom
	}
	v.NextDate = last.In(korea).AddDate(0, 0, wait).Format(time.DateOnly)
	v.Due = v.NextDate <= s.now().In(korea).Format(time.DateOnly)
	return v, nil
}

// ask uses the account's own figures when they make a fair question, and made-up ones otherwise.
func (s *Learning) ask(ctx context.Context, l lesson, accountID string, turn int) (LessonQuestion, error) {
	x, basis, err := s.own(ctx, l.id, accountID)
	if err != nil {
		return LessonQuestion{}, err
	}
	q, _, ok := build(l, x)
	if !ok {
		x, basis = l.examples[turn%len(l.examples)], ""
		q, _, _ = build(l, x)
	}
	out := LessonQuestion{Key: formatKey(x), Prompt: q.prompt, Basis: basis, Own: basis != "", Choices: []string{}}
	if !out.Own {
		out.Basis = "예시 숫자"
	}
	for _, c := range q.choices {
		out.Choices = append(out.Choices, percent(c))
	}
	return out, nil
}

// own is the account's figures for a lesson; none when it has none.
func (s *Learning) own(ctx context.Context, id, accountID string) ([]float64, string, error) {
	missing := func(err error) error {
		if errors.Is(err, ErrNotFound) || errors.Is(err, ErrUnavailable) {
			return nil
		}
		return err
	}
	if accountID == "" && id != "tries" {
		return nil, "", nil
	}
	switch id {
	case "drawdown":
		v, err := s.risk.Get(ctx, accountID)
		if err != nil || v.Risk == nil {
			return nil, "", missing(err)
		}
		return rounded(v.Risk.MaxDrawdownPct.Abs()), "기록에서 가장 크게 떨어졌던 폭", nil
	case "loss", "currency":
		v, err := s.portfolio.Latest(ctx, accountID)
		if err != nil || !v.Quality.IsComplete() {
			return nil, "", missing(err)
		}
		if id == "currency" {
			return rounded(v.CurrencyExposure.USDEffectivePct), "계좌에서 달러에 따라 움직이는 비중", nil
		}
		p, err := s.principles.Get(ctx)
		if err != nil {
			return nil, "", err
		}
		return rounded(v.MarketExposure.InvestedPct, p.Principles.CrashPct), "계좌의 투자 비중과 투자 원칙의 폭락 가정", nil
	case "tries":
		v, err := s.backtests.List(ctx)
		if err != nil {
			return nil, "", err
		}
		return []float64{float64(v.Tries)}, "지금까지 돌린 백테스트의 가짓수", nil
	}
	return nil, "", nil
}

func rounded(x ...decimal.Decimal) []float64 {
	out := make([]float64, len(x))
	for i, d := range x {
		out[i] = d.Round(1).InexactFloat64()
	}
	return out
}

// build also sorts the choices, and says which is right. False when the
// figures make no fair question: out of range, or two choices alike.
func build(l lesson, x []float64) (question, int, bool) {
	if len(x) != len(l.examples[0]) {
		return question{}, 0, false
	}
	q, ok := l.make(x)
	if !ok {
		return q, 0, false
	}
	right := percent(q.choices[0])
	slices.Sort(q.choices)
	at := -1
	for i, c := range q.choices {
		if percent(c) == right {
			at = i
		}
		if i > 0 && percent(c) == percent(q.choices[i-1]) {
			return q, 0, false
		}
	}
	return q, at, true
}

func formatKey(x []float64) string {
	s := make([]string, len(x))
	for i, f := range x {
		s[i] = strconv.FormatFloat(f, 'f', -1, 64)
	}
	return strings.Join(s, ",")
}

func parseKey(key string, n int) ([]float64, bool) {
	parts := strings.Split(key, ",")
	if len(parts) != n {
		return nil, false
	}
	out := make([]float64, n)
	for i, p := range parts {
		f, err := strconv.ParseFloat(p, 64)
		if err != nil || !(f > -1000 && f < 1000) { // also NaN
			return nil, false
		}
		out[i] = f
	}
	return out, true
}
