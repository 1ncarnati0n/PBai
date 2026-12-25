// Package claude lets the agent use Anthropic's Messages API.
package claude

import (
	"context"
	"encoding/json"
	"fmt"
	"slices"

	"github.com/anthropics/anthropic-sdk-go/v2"
	"github.com/anthropics/anthropic-sdk-go/v2/option"
	"github.com/shopspring/decimal"

	"github.com/1ncarnati0n/PBai_backEnd/internal/agent"
)

// price is in dollars per million tokens: input, written to and read from the
// five-minute cache, and output. Checked 2026-12-25 against
// platform.claude.com/docs/en/about-claude/pricing.
type price struct{ input, write, read, output string }

var prices = map[string]price{
	"claude-opus-5-6":   {"4", "5", "0.20", "20"},
	"claude-opus-5-5":   {"4", "5", "0.20", "20"},
	"claude-sonnet-5-6": {"2", "2.50", "0.10", "10"},
	"claude-sonnet-5-5": {"2", "2.50", "0.10", "10"},
}

// standIn answers when a model's safeguards decline a question. It costs the
// same as the model it stands in for, so the most a call can cost is twice one attempt.
var standIn = map[string]string{"claude-opus-5-6": "claude-opus-5-5", "claude-sonnet-5-6": "claude-sonnet-5-5"}

const (
	// maxTokens usually bounds thinking and answer together, and with them what a call can cost.
	maxTokens = 8000
	// overhead covers what the API adds to a request that has tools; it is under 300 tokens.
	overhead = 1000
)

type Model struct {
	client anthropic.Client
	id     string
}

// New takes the key as an argument and reads nothing from the environment, so
// that a key or sign-in meant for another program is never used here, nor this one there.
func New(key, id string, opts ...option.RequestOption) (*Model, error) {
	if _, ok := standIn[id]; !ok {
		return nil, fmt.Errorf("no price is known for the model %q", id)
	}
	opts = append([]option.RequestOption{
		option.WithoutEnvironmentDefaults(), option.WithEnvironmentProduction(), option.WithAPIKey(key),
		// A call that timed out may have been billed, so trying again could pass the limit.
		option.WithMaxRetries(0),
	}, opts...)
	return &Model{client: anthropic.NewClient(opts...), id: id}, nil
}

func (m *Model) Name() string   { return m.id }
func (m *Model) Invented() bool { return false }

func (m *Model) Start(p agent.Prompt) agent.Session {
	params := anthropic.BetaMessageNewParams{
		Model:        m.id,
		MaxTokens:    maxTokens,
		System:       []anthropic.BetaTextBlockParam{{Text: p.System, CacheControl: anthropic.NewBetaCacheControlEphemeralParam()}},
		CacheControl: anthropic.NewBetaCacheControlEphemeralParam(), // on the last block, so each step reads the one before
		OutputConfig: anthropic.BetaOutputConfigParam{Effort: anthropic.BetaOutputConfigEffortMedium},
		Betas:        []anthropic.AnthropicBeta{anthropic.AnthropicBetaServerSideFallback2026_07_01},
		Fallbacks:    anthropic.BetaFallbacksParamUnion{OfBetaFallbackArray: []anthropic.BetaFallbackParam{{Model: standIn[m.id]}}},
	}
	if p.MaxTokens > 0 {
		params.MaxTokens = p.MaxTokens
	}
	if p.Schema != nil {
		params.OutputConfig.Format = anthropic.BetaJSONOutputFormatParam{Schema: p.Schema}
	}
	for _, t := range p.Tools {
		properties, required := map[string]any{}, []string{}
		for name, values := range t.Args {
			properties[name] = map[string]any{"type": "string", "enum": values}
			required = append(required, name)
		}
		slices.Sort(required)
		params.Tools = append(params.Tools, anthropic.BetaToolUnionParam{OfTool: &anthropic.BetaToolParam{
			Name: t.Name, Description: anthropic.String(t.Description), Strict: anthropic.Bool(true),
			InputSchema: anthropic.BetaToolInputSchemaParam{Properties: properties, Required: required, ExtraFields: map[string]any{"additionalProperties": false}},
		}})
	}
	for _, t := range p.Past {
		params.Messages = append(params.Messages, anthropic.NewBetaUserMessage(anthropic.NewBetaTextBlock(t.Question)),
			assistant(anthropic.NewBetaTextBlock(t.Answer)))
	}
	return &session{client: m.client, params: params, price: prices[m.id]}
}

func assistant(blocks ...anthropic.BetaContentBlockParamUnion) anthropic.BetaMessageParam {
	return anthropic.BetaMessageParam{OfAssistant: &anthropic.BetaAssistantMessageParam{Content: blocks}}
}

// session only appends to params.Messages: the API ties a reply's thinking to
// everything that came before it and refuses it after an edit.
type session struct {
	client anthropic.Client
	params anthropic.BetaMessageNewParams
	price  price
}

func (s *session) with(in agent.Input) anthropic.BetaMessageNewParams {
	var blocks []anthropic.BetaContentBlockParamUnion
	for _, r := range in.Results {
		blocks = append(blocks, anthropic.NewBetaToolResultBlock(r.CallID, r.Text, r.Failed))
	}
	if len(in.Results) == 0 {
		blocks = append(blocks, anthropic.NewBetaTextBlock(in.Text))
	}
	p := s.params
	p.Messages = append(slices.Clip(p.Messages), anthropic.NewBetaUserMessage(blocks...))
	return p
}

// Ceiling takes every byte sent for a token, which is more than there can be,
// all of it written to the cache, and the longest reply, for both attempts.
func (s *session) Ceiling(in agent.Input) (decimal.Decimal, error) {
	body, err := json.Marshal(s.with(in))
	if err != nil {
		return decimal.Zero, err
	}
	once := cost(s.price, 0, int64(len(body)+overhead), 0, s.params.MaxTokens)
	return once.Mul(decimal.NewFromInt(2)), nil
}

func (s *session) Next(ctx context.Context, in agent.Input) (agent.Reply, error) {
	params := s.with(in)
	msg, err := s.client.Beta.Messages.New(ctx, params)
	if err != nil {
		return agent.Reply{}, err
	}
	r := agent.Reply{Model: msg.Model, Usage: usage(msg), Detail: string(msg.StopReason)}

	// What a model wrote before it was declined and another took over: its
	// thinking and tool calls must not be sent back or run.
	from := 0
	for i, b := range msg.Content {
		if b.Type == "fallback" {
			from = i
		}
	}
	var said []anthropic.BetaContentBlockParamUnion
	for i, b := range msg.Content {
		if i < from && b.Type != "text" && b.Type != "fallback" {
			continue
		}
		said = append(said, b.ToParam())
		switch b := b.AsAny().(type) {
		case anthropic.BetaTextBlock:
			r.Text += b.Text
		case anthropic.BetaToolUseBlock:
			c := agent.Call{ID: b.ID, Name: b.Name}
			if err := json.Unmarshal([]byte(b.JSON.Input.Raw()), &c.Args); err != nil {
				c.Args = nil // the tool then says what it needs
			}
			r.Calls = append(r.Calls, c)
		}
	}
	params.Messages = append(params.Messages, assistant(said...))
	s.params = params

	switch msg.StopReason {
	case anthropic.BetaStopReasonEndTurn, anthropic.BetaStopReasonStopSequence:
		r.Stop = agent.StopDone
	case anthropic.BetaStopReasonToolUse:
		r.Stop = agent.StopTools
	case anthropic.BetaStopReasonRefusal:
		r.Stop = agent.StopRefused
	case anthropic.BetaStopReasonMaxTokens:
		r.Stop = agent.StopLength
	default: // also schema_enforcement_failed, whose calls may be cut short
		r.Stop = agent.StopOther
	}
	if r.Stop != agent.StopTools {
		r.Calls = nil
	}
	return r, nil
}

// usage adds up every attempt, each at the price of the model that made it.
func usage(msg *anthropic.BetaMessage) agent.Usage {
	var u agent.Usage
	add := func(model string, input, written, read, output int64) {
		p, ok := prices[model]
		if !ok { // not one we asked for: take the dearest known
			p = prices["claude-opus-5-6"]
		}
		u.CostUSD = u.CostUSD.Add(cost(p, input, written, read, output))
		u.Input, u.Cached, u.Output = u.Input+input+written+read, u.Cached+read, u.Output+output
	}
	for _, x := range msg.Usage.Iterations {
		add(x.Model, x.InputTokens, x.CacheCreationInputTokens, x.CacheReadInputTokens, x.OutputTokens)
	}
	if len(msg.Usage.Iterations) == 0 {
		x := msg.Usage
		add(msg.Model, x.InputTokens, x.CacheCreationInputTokens, x.CacheReadInputTokens, x.OutputTokens)
	}
	return u
}

func cost(p price, input, written, read, output int64) decimal.Decimal {
	part := func(price string, n int64) decimal.Decimal {
		return decimal.RequireFromString(price).Mul(decimal.NewFromInt(n))
	}
	return part(p.input, input).Add(part(p.write, written)).Add(part(p.read, read)).Add(part(p.output, output)).Shift(-6)
}
