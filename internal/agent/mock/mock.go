// Package mock is a stand-in for a model: it reads the real tools and writes
// set phrases around what they return, so that everything but the words can be
// tried without a key or a bill.
package mock

import (
	"context"
	"encoding/json"
	"regexp"
	"strings"

	"github.com/shopspring/decimal"

	"github.com/1ncarnati0n/PBai_backEnd/internal/agent"
)

type Model struct{}

func New() Model { return Model{} }

func (Model) Name() string   { return "지어낸 답" }
func (Model) Invented() bool { return true }

func (Model) Start(p agent.Prompt) agent.Session {
	if p.Schema != nil {
		return &proposer{}
	}
	return &session{}
}

// proposer makes one candidate from the first abstract it is given and one
// from a paper that does not exist, and holds on to both when told.
type proposer struct{ reply string }

var sourceRE = regexp.MustCompile(`<source id="([^"]+)"[^>]*>\n제목: ([^\n]+)\n초록: ([^\n]+)`)

func (p *proposer) Ceiling(agent.Input) (decimal.Decimal, error) { return decimal.Zero, nil }

func (p *proposer) Next(ctx context.Context, in agent.Input) (agent.Reply, error) {
	if err := ctx.Err(); err != nil {
		return agent.Reply{}, err
	}
	if p.reply == "" {
		type m = map[string]any
		candidate := func(name string, stock, trend int, id, title, quote string) m {
			return m{"name": name, "hypothesis": "지어낸 후보입니다. 화면을 시험하려고 첫 자료를 그대로 인용합니다.", "against": "지어낸 것이라 근거가 없습니다.",
				"weights": []m{{"asset": "us_stock", "pct": stock}, {"asset": "us_bond", "pct": 100 - stock}}, "rebalance": "yearly", "trendMonths": trend,
				"citations": []m{{"id": id, "title": title, "quote": quote}}}
		}
		list := []m{}
		if f := sourceRE.FindStringSubmatch(in.Text); f != nil {
			quote := []rune(f[3])
			list = append(list, candidate("지어낸 후보: 추세로 줄이기", 60, 10, f[1], f[2], string(quote[:min(len(quote), 160)])))
		}
		list = append(list, candidate("지어낸 후보: 없는 논문", 80, 0, "doi:10.0000/does.not.exist", "A Paper That Was Never Written", "This sentence was never printed anywhere at all."))
		text, err := json.Marshal(m{"none": "", "candidates": list})
		if err != nil {
			return agent.Reply{}, err
		}
		p.reply = string(text)
	}
	return agent.Reply{Stop: agent.StopDone, Model: Model{}.Name(), Text: p.reply}, nil
}

type session struct{ question string }

func (s *session) Ceiling(agent.Input) (decimal.Decimal, error) { return decimal.Zero, nil }

var topics = []struct {
	words []string
	tool  string
}{
	{[]string{"목표"}, "get_targets"},
	{[]string{"벌었", "성과", "수익"}, "get_returns"},
	{[]string{"위험", "떨어", "낙폭"}, "get_risk"},
	{[]string{"원칙", "상한"}, "get_principles"},
	{[]string{"알림"}, "get_alerts"},
	{[]string{"전략", "백테스트"}, "get_strategies"},
}

func (s *session) Next(ctx context.Context, in agent.Input) (agent.Reply, error) {
	if err := ctx.Err(); err != nil {
		return agent.Reply{}, err
	}
	r := agent.Reply{Stop: agent.StopDone, Model: Model{}.Name()}
	switch {
	case s.question == "":
		s.question = in.Text
		r.Stop = agent.StopTools
		if _, rest, ok := strings.Cut(in.Text, "(배우기 주제 "); ok {
			topic, _, _ := strings.Cut(rest, " ")
			r.Calls = []agent.Call{{ID: "1", Name: "get_lesson", Args: map[string]string{"topic": topic}}}
			return r, nil
		}
		name := "get_portfolio"
		for _, t := range topics {
			for _, w := range t.words {
				if strings.Contains(in.Text, w) {
					name = t.tool
				}
			}
		}
		r.Calls = []agent.Call{{ID: "1", Name: name}}
	case len(in.Results) > 0 && strings.Contains(s.question, "(배우기 주제 "):
		r.Text = "지어낸 답입니다. 힌트를 하나 드리면, 떨어지거나 오른 뒤에는 바탕이 되는 값이 바뀝니다. [[예:100]]에서 시작해 한 걸음씩 적어 보세요."
	case len(in.Results) > 0:
		var b strings.Builder
		b.WriteString("지어낸 답입니다. 화면을 시험하려고 도구가 준 값을 그대로 늘어놓습니다.\n")
		n := 0
		for line := range strings.Lines(in.Results[0].Text) {
			if f := strings.Split(line, " | "); len(f) == 3 && n < 6 {
				b.WriteString("- " + f[1] + ": [[" + f[0] + "]]\n")
				n++
			}
		}
		if n == 0 {
			b.WriteString(in.Results[0].Text)
		}
		if strings.Contains(s.question, "근거 없는") {
			b.WriteString("그리고 근거 없이 총자산이 98,765,432원이라고 적어 봅니다.")
		}
		r.Text = b.String()
	default: // asked to write it again: it cannot
		r.Text = "지어낸 답입니다. 다시 써도 근거 없는 98,765,432원이 남습니다."
	}
	return r, nil
}
