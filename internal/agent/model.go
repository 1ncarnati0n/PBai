package agent

import (
	"context"

	"github.com/shopspring/decimal"
)

// Model answers by way of tools. The agent does not know whose it is, so
// another way of reaching one can be put in its place.
type Model interface {
	Name() string
	Invented() bool // answers are made up, for trying the screens
	Start(Prompt) Session
}

type Prompt struct {
	System    string
	Tools     []ToolSpec
	Schema    map[string]any // of the reply, when it is to be JSON
	MaxTokens int64          // of one reply, thinking included; 0 for the usual
	Past      []Turn         // earlier questions of the conversation, oldest first
}

type Turn struct{ Question, Answer string }

type ToolSpec struct {
	Name        string
	Description string
	// Args are the string arguments, each with the values it may take. All are required.
	Args map[string][]string
}

// Session is one run's exchange. It only ever grows: what was sent stays as it was.
type Session interface {
	// Ceiling is the most that Next(in) can cost.
	Ceiling(in Input) (decimal.Decimal, error)
	// Next sends in and waits for the reply. The cost of a failed call is not known.
	Next(ctx context.Context, in Input) (Reply, error)
}

// Input is either the user's text or the results of every tool the last reply called.
type Input struct {
	Text    string
	Results []ToolResult
}

type ToolResult struct {
	CallID string
	Text   string
	Failed bool
}

type Stop string

const (
	StopDone    Stop = "done"
	StopTools   Stop = "tools"
	StopRefused Stop = "refused"
	StopLength  Stop = "length"
	StopOther   Stop = "other"
)

type Reply struct {
	Text   string
	Calls  []Call // only when Stop is StopTools
	Stop   Stop
	Model  string // who answered; another than asked for after a refusal
	Usage  Usage
	Detail string // for the log
}

type Call struct {
	ID, Name string
	Args     map[string]string
}

type Usage struct {
	CostUSD decimal.Decimal `json:"costUsd"`
	Input   int64           `json:"input"`
	Cached  int64           `json:"cached"`
	Output  int64           `json:"output"`
}
