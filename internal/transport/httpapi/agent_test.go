package httpapi

import (
	"fmt"
	"testing"
	"time"

	"github.com/1ncarnati0n/PBai_backEnd/internal/agent"
	"github.com/1ncarnati0n/PBai_backEnd/internal/app"
)

func TestAgentOverHTTP(t *testing.T) {
	srv := newServer(t)
	url := srv.URL + "/api/v1/agent"
	if v := call[agent.StatusView](t, "GET", url, "", 200); !v.Ready || !v.Invented || v.LimitUSD.String() != "10" {
		t.Errorf("%+v", v)
	}
	if v := call[agent.StatusView](t, "PUT", url+"/limit", `{"base":0,"limitUsd":"5"}`, 200); v.LimitUSD.String() != "5" || v.Version != 1 {
		t.Errorf("%+v", v)
	}
	call[map[string]any](t, "PUT", url+"/limit", `{"base":0,"limitUsd":"6"}`, 409)
	call[map[string]any](t, "PUT", url+"/limit", `{"base":1,"limitUsd":"-1"}`, 422)

	accounts := call[struct{ Accounts []struct{ ID string } }](t, "GET", srv.URL+"/api/v1/accounts", "", 200).Accounts
	call[map[string]any](t, "POST", url+"/runs", `{"accountId":"x","conversationId":"","question":"질문","topic":""}`, 404)
	run := call[agent.RunView](t, "POST", url+"/runs", fmt.Sprintf(`{"accountId":%q,"conversationId":"","question":"지금 어때요?","topic":""}`, accounts[0].ID), 200)
	for end := time.Now().Add(5 * time.Second); run.State == "running" && time.Now().Before(end); time.Sleep(10 * time.Millisecond) {
		run = call[agent.RunView](t, "GET", url+"/runs/"+run.ID, "", 200)
	}
	if run.State != "done" || len(run.Answer) == 0 {
		t.Errorf("%+v", run)
	}
	if v := call[agent.RunsView](t, "GET", url+"/runs", "", 200); len(v.Items) != 1 {
		t.Errorf("%+v", v)
	}
	call[agent.RunView](t, "POST", url+"/runs/"+run.ID+"/cancel", "", 200)
	call[map[string]any](t, "GET", url+"/runs/x", "", 404)
}

func TestLearningOverHTTP(t *testing.T) {
	srv := newServer(t)
	url := srv.URL + "/api/v1/learning"
	if v := call[app.LearningView](t, "GET", url, "", 200); len(v.Topics) != 7 {
		t.Errorf("%+v", v)
	}
	l := call[app.LessonView](t, "GET", url+"/cost", "", 200)
	v := call[app.LessonView](t, "POST", url+"/cost/answer", fmt.Sprintf(`{"key":%q,"choice":0}`, l.Question.Key), 200)
	if v.Result == nil || v.Result.Helped || v.Answers != 1 {
		t.Errorf("%+v", v)
	}
	if v := call[app.LessonView](t, "POST", url+"/cost/read", "", 200); v.Text == "" || !v.Helped {
		t.Errorf("%+v", v)
	}
	call[map[string]any](t, "POST", url+"/cost/answer", `{"key":"x","choice":0}`, 422)
	call[map[string]any](t, "GET", url+"/x", "", 404)
}

func TestResearchOverHTTP(t *testing.T) {
	srv := newServer(t)
	url := srv.URL + "/api/v1/research"
	if v := call[app.ResearchView](t, "GET", url, "", 200); len(v.Papers) != 0 || v.LookedAt != nil {
		t.Errorf("%+v", v)
	}
	call[map[string]any](t, "POST", url+"/candidates", "", 409) // nothing to read
	if v := call[app.ResearchView](t, "POST", url+"/refresh", "", 200); len(v.Papers) != 2 || v.Unread != 2 {
		t.Errorf("%+v", v)
	}
	if v := call[app.ResearchView](t, "POST", url+"/papers", `{"ref":"978-0-00-000000-2","note":"아껴 쓰라는 책"}`, 200); v.Unread != 3 || !v.Papers[0].ByUser {
		t.Errorf("%+v", v)
	}
	call[map[string]any](t, "POST", url+"/papers", `{"ref":"10.0000/none","note":""}`, 422)
	call[map[string]any](t, "POST", url+"/papers", `{"ref":"10.0000/pbai.withdrawn","note":""}`, 422)
	run := call[agent.RunView](t, "POST", url+"/candidates", "", 200)
	for end := time.Now().Add(5 * time.Second); run.State == "running" && time.Now().Before(end); time.Sleep(10 * time.Millisecond) {
		run = call[agent.RunView](t, "GET", srv.URL+"/api/v1/agent/runs/"+run.ID, "", 200)
	}
	v := call[app.ResearchView](t, "GET", url, "", 200)
	if run.State != "done" || v.Unread != 3 || len(v.Candidates) != 2 || (len(v.Candidates[0].Problems) == 0) == (len(v.Candidates[1].Problems) == 0) {
		t.Errorf("%+v %+v", run, v.Candidates)
	}
}
