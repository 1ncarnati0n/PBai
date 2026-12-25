package claude

import (
	"context"
	"encoding/json"
	"io"
	"net/http"
	"net/http/httptest"
	"strings"
	"testing"

	"github.com/anthropics/anthropic-sdk-go/v2/option"
	"github.com/shopspring/decimal"

	"github.com/1ncarnati0n/PBai_backEnd/internal/agent"
)

type request struct {
	Model        string            `json:"model"`
	MaxTokens    int               `json:"max_tokens"`
	Messages     []json.RawMessage `json:"messages"`
	Tools        []map[string]any  `json:"tools"`
	Fallbacks    []map[string]any  `json:"fallbacks"`
	OutputConfig map[string]any    `json:"output_config"`
}

// serve answers with bodies in turn, and gives the requests and their headers.
func serve(t *testing.T, bodies ...string) (*Model, *[]request, *[]http.Header) {
	t.Helper()
	var got []request
	var heads []http.Header
	srv := httptest.NewServer(http.HandlerFunc(func(w http.ResponseWriter, r *http.Request) {
		b, _ := io.ReadAll(r.Body)
		var x request
		if err := json.Unmarshal(b, &x); err != nil {
			t.Error(err)
		}
		got, heads = append(got, x), append(heads, r.Header)
		w.Header().Set("content-type", "application/json")
		if len(got) > len(bodies) {
			w.WriteHeader(http.StatusInternalServerError)
			return
		}
		io.WriteString(w, bodies[len(got)-1])
	}))
	t.Cleanup(srv.Close)
	m, err := New("test-key", "claude-opus-5-6", option.WithBaseURL(srv.URL))
	if err != nil {
		t.Fatal(err)
	}
	return m, &got, &heads
}

const (
	toolUse = `{"id":"m1","type":"message","role":"assistant","model":"claude-opus-5-6","stop_reason":"tool_use","content":[
		{"type":"thinking","thinking":"","signature":"sig-1"},
		{"type":"tool_use","id":"t1","name":"get_lesson","input":{"topic":"cost"}}],
		"usage":{"input_tokens":100,"cache_creation_input_tokens":2000,"cache_read_input_tokens":0,"output_tokens":50}}`
	answer = `{"id":"m2","type":"message","role":"assistant","model":"claude-opus-5-6","stop_reason":"end_turn","content":[{"type":"text","text":"답"}],
		"usage":{"input_tokens":10,"cache_creation_input_tokens":0,"cache_read_input_tokens":1000000,"output_tokens":100}}`
	stoodIn = `{"id":"m3","type":"message","role":"assistant","model":"claude-opus-5-5","stop_reason":"tool_use","content":[
		{"type":"tool_use","id":"dead","name":"get_risk","input":{}},
		{"type":"fallback","from":{"model":"claude-opus-5-6"},"to":{"model":"claude-opus-5-5"}},
		{"type":"tool_use","id":"live","name":"get_risk","input":{}}],
		"usage":{"input_tokens":1,"output_tokens":1,"iterations":[
			{"type":"message","model":"claude-opus-5-6","input_tokens":1000,"output_tokens":100,"cache_read_input_tokens":0,"cache_creation_input_tokens":0},
			{"type":"fallback_message","model":"claude-opus-5-5","input_tokens":1000,"output_tokens":200,"cache_read_input_tokens":0,"cache_creation_input_tokens":0}]}}`
)

var prompt = agent.Prompt{System: "지침", Past: []agent.Turn{{Question: "전에", Answer: "답"}},
	Tools: []agent.ToolSpec{{Name: "get_risk", Description: "x"}, {Name: "get_lesson", Description: "y", Args: map[string][]string{"topic": {"cost"}}}}}

func TestExchangeOnlyGrows(t *testing.T) {
	t.Setenv("ANTHROPIC_API_KEY", "someone-elses")
	m, got, heads := serve(t, toolUse, answer)
	s := m.Start(prompt)
	r, err := s.Next(t.Context(), agent.Input{Text: "질문"})
	if err != nil || r.Stop != agent.StopTools || len(r.Calls) != 1 || r.Calls[0].Args["topic"] != "cost" {
		t.Fatalf("%v %+v", err, r)
	}
	// 100×4 + 2000×5 + 50×20 dollars per million
	if !r.Usage.CostUSD.Equal(decimal.RequireFromString("0.0114")) || r.Usage.Input != 2100 {
		t.Errorf("%+v", r.Usage)
	}
	r, err = s.Next(t.Context(), agent.Input{Results: []agent.ToolResult{{CallID: "t1", Text: "F1 | 비용"}}})
	if err != nil || r.Stop != agent.StopDone || r.Text != "답" || !r.Usage.CostUSD.Equal(decimal.RequireFromString("0.20204")) {
		t.Fatalf("%v %+v", err, r)
	}

	first, second := (*got)[0], (*got)[1]
	if len(first.Messages) != 3 || len(second.Messages) != 5 {
		t.Fatalf("%d, then %d messages", len(first.Messages), len(second.Messages))
	}
	for i := range first.Messages {
		if string(first.Messages[i]) != string(second.Messages[i]) {
			t.Errorf("message %d changed: %s", i, second.Messages[i])
		}
	}
	if !strings.Contains(string(second.Messages[3]), "sig-1") || !strings.Contains(string(second.Messages[4]), `"tool_use_id":"t1"`) {
		t.Errorf("%s %s", second.Messages[3], second.Messages[4])
	}
	if first.OutputConfig["effort"] != "medium" || first.Fallbacks[0]["model"] != "claude-opus-5-5" || first.MaxTokens != maxTokens {
		t.Errorf("%+v", first)
	}
	for _, x := range first.Tools {
		schema := x["input_schema"].(map[string]any)
		if x["strict"] != true || schema["additionalProperties"] != false || schema["type"] != "object" || schema["properties"] == nil {
			t.Errorf("%+v", x)
		}
	}
	if h := (*heads)[0]; h.Get("Authorization") != "Bearer test-key" || !strings.Contains(h.Get("anthropic-beta"), "server-side-fallback") {
		t.Errorf("%v", h)
	}
}

// Only what the model that took over asked for is run, and both attempts are paid.
func TestStandIn(t *testing.T) {
	m, got, _ := serve(t, stoodIn, answer)
	s := m.Start(prompt)
	r, err := s.Next(t.Context(), agent.Input{Text: "질문"})
	if err != nil || len(r.Calls) != 1 || r.Calls[0].ID != "live" || r.Model != "claude-opus-5-5" || !r.Usage.CostUSD.Equal(decimal.RequireFromString("0.014")) {
		t.Fatalf("%v %+v", err, r)
	}
	if _, err = s.Next(t.Context(), agent.Input{Results: []agent.ToolResult{{CallID: "live", Text: "x"}}}); err != nil {
		t.Fatal(err)
	}
	if said := string((*got)[1].Messages[3]); strings.Contains(said, "dead") || !strings.Contains(said, "live") {
		t.Error(said)
	}
}

func TestStops(t *testing.T) {
	for reason, want := range map[string]agent.Stop{"refusal": agent.StopRefused, "max_tokens": agent.StopLength, "schema_enforcement_failed": agent.StopOther, "pause_turn": agent.StopOther} {
		m, _, _ := serve(t, strings.Replace(toolUse, `"stop_reason":"tool_use"`, `"stop_reason":"`+reason+`"`, 1))
		r, err := m.Start(prompt).Next(t.Context(), agent.Input{Text: "질문"})
		if err != nil || r.Stop != want || r.Calls != nil {
			t.Errorf("%s: %v %+v", reason, err, r)
		}
	}
}

func TestFailedCallIsNotRepeated(t *testing.T) {
	m, got, _ := serve(t)
	if _, err := m.Start(prompt).Next(context.Background(), agent.Input{Text: "질문"}); err == nil || len(*got) != 1 {
		t.Errorf("%v after %d requests", err, len(*got))
	}
}

func TestReplyInJSON(t *testing.T) {
	m, got, _ := serve(t, answer)
	p := agent.Prompt{System: "지침", Schema: map[string]any{"type": "object"}, MaxTokens: 16_000}
	if _, err := m.Start(p).Next(t.Context(), agent.Input{Text: "질문"}); err != nil {
		t.Fatal(err)
	}
	x := (*got)[0]
	format, _ := x.OutputConfig["format"].(map[string]any)
	if format["type"] != "json_schema" || format["schema"] == nil || x.OutputConfig["effort"] != "medium" || x.MaxTokens != 16_000 || len(x.Tools) != 0 {
		t.Errorf("%+v", x)
	}
}

func TestCeilingAndUnknownModel(t *testing.T) {
	m, _, _ := serve(t)
	most, err := m.Start(prompt).Ceiling(agent.Input{Text: strings.Repeat("가", 10_000)})
	// 30,000 bytes at the cache price and 8,000 tokens out, twice, and a little more
	if err != nil || most.LessThan(decimal.RequireFromString("0.62")) || most.GreaterThan(decimal.RequireFromString("0.66")) {
		t.Errorf("%v %s", err, most)
	}
	if _, err := New("k", "claude-unknown"); err == nil {
		t.Error("a model without a price was taken")
	}
}
