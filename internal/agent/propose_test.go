package agent

import (
	"context"
	"encoding/json"
	"errors"
	"strings"
	"testing"

	"github.com/1ncarnati0n/PBai_backEnd/internal/app"
)

func proposes(t *testing.T, edit func(c map[string]any)) string {
	t.Helper()
	c := map[string]any{"name": "추세로 줄이기", "hypothesis": "열 달 평균 아래에서 빠져나오면 덜 떨어진다", "against": "오르는 장에서 뒤처진다",
		"weights": []map[string]any{{"asset": "us_stock", "pct": 60}, {"asset": "us_bond", "pct": 40}}, "rebalance": "yearly", "trendMonths": 10,
		"citations": []map[string]any{{"id": "doi:10.0000/pbai.trend", "title": "Invented Paper on Trend Rules", "quote": "A ten-month moving average rule reduced the drawdown of a stock and bond portfolio"}}}
	if edit != nil {
		edit(c)
	}
	b, err := json.Marshal(map[string]any{"none": "", "candidates": []any{c}})
	if err != nil {
		t.Fatal(err)
	}
	return string(b)
}

func search(t *testing.T, a *Agent) RunView {
	t.Helper()
	v, err := a.Propose(ctx)
	if err != nil {
		t.Fatal(err)
	}
	a.idle.Wait()
	if v, err = a.Run(ctx, v.ID); err != nil {
		t.Fatal(err)
	}
	return v
}

func fakePaper(c map[string]any) {
	c["citations"] = []map[string]any{{"id": "10.0000/nowhere", "title": "No Such Paper", "quote": "A sentence that nobody has ever printed anywhere."}}
}

func TestMadeUpPaperIsMendedOrScreenedOut(t *testing.T) {
	m := &scripted{replies: []func(context.Context, Input) (Reply, error){says(proposes(t, fakePaper)), says(proposes(t, nil))}}
	a, account := newAgent(t, m)
	if _, err := a.Propose(ctx); !errors.Is(err, app.ErrConflict) {
		t.Errorf("nothing to read, yet: %v", err)
	}
	research := a.sources.Research
	if _, err := research.Refresh(ctx); err != nil {
		t.Fatal(err)
	}
	v := search(t, a)
	if v.State != "done" || !strings.Contains(m.got[1].Text, "그런 자료가 없습니다") {
		t.Fatalf("%+v", v)
	}
	r, err := research.Get(ctx)
	if err != nil || len(r.Candidates) != 1 || len(r.Candidates[0].Problems) != 0 || !r.Candidates[0].Citations[0].Found || r.Unread != 0 {
		t.Fatalf("%v %+v", err, r)
	}
	// Nothing was registered or tested on the way, and nothing of the account went out.
	if s, err := a.sources.Strategies.List(ctx); err != nil || len(s.Items) != 0 {
		t.Errorf("%v %+v", err, s)
	}
	if b, err := a.sources.Backtests.List(ctx); err != nil || b.Tries != 0 {
		t.Errorf("%v %+v", err, b)
	}
	if strings.Contains(m.sent(), account.ID) {
		t.Error("the account went out")
	}

	// One that is made up twice is kept, and marked; a note makes its paper worth reading again.
	if _, err := research.Add(ctx, "10.0000/pbai.trend", "열 달 평균 규칙"); err != nil {
		t.Fatal(err)
	}
	m.replies = append(m.replies, says(proposes(t, fakePaper)), says(proposes(t, fakePaper)))
	if v = search(t, a); v.State != "done" || !strings.Contains(v.Answer[0].Text, "걸러진 후보 1개") {
		t.Fatalf("%+v", v)
	}
	if r, err = research.Get(ctx); err != nil || len(r.Candidates) != 2 || len(r.Candidates[0].Problems) == 0 || r.Candidates[0].Citations[0].Found {
		t.Errorf("%v %+v", err, r.Candidates)
	}
}

func TestProposalFiguresAndSecondCall(t *testing.T) {
	invented := func(c map[string]any) { c["hypothesis"] = "해마다 12.3% 벌고 60%만 주식에 둔다" }
	m := &scripted{replies: []func(context.Context, Input) (Reply, error){
		says(proposes(t, invented)),
		func(context.Context, Input) (Reply, error) { return Reply{}, errors.New("connection lost") },
	}}
	a, _ := newAgent(t, m)
	if _, err := a.sources.Research.Refresh(ctx); err != nil {
		t.Fatal(err)
	}
	if v := search(t, a); v.State != "done" { // what was paid for is not thrown away
		t.Fatalf("%+v", v)
	}
	r, err := a.sources.Research.Get(ctx)
	if err != nil || len(r.Candidates) != 1 || len(r.Candidates[0].Problems) != 1 || !strings.HasSuffix(r.Candidates[0].Problems[0], ": 12.3%") {
		t.Errorf("%v %+v", err, r.Candidates)
	}
}

func TestNothingProposedIsAnAnswer(t *testing.T) {
	m := &scripted{replies: []func(context.Context, Input) (Reply, error){says(`{"none":"뒷받침이 약합니다","candidates":[]}`)}}
	a, _ := newAgent(t, m)
	if _, err := a.sources.Research.Refresh(ctx); err != nil {
		t.Fatal(err)
	}
	v := search(t, a)
	if r, err := a.sources.Research.Get(ctx); err != nil || v.State != "done" || len(m.got) != 1 || r.LastNone != "뒷받침이 약합니다" || r.Unread != 0 {
		t.Errorf("%v %+v %+v", err, v, r)
	}
}
