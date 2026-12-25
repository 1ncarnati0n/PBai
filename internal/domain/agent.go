package domain

import (
	"time"

	"github.com/shopspring/decimal"
)

// AgentRun is one question put to the agent. What came of it is in its events.
type AgentRun struct {
	ID             string
	ConversationID string // runs of one conversation share it
	AccountID      string // whose figures the tools read; the model cannot choose
	Topic          string // the lesson asked about; may be empty
	StartedAt      time.Time
	Question       string // as typed; what was sent is in the events
}

type AgentEventKind string

const (
	AgentSent  AgentEventKind = "sent"  // text handed to the model
	AgentCall  AgentEventKind = "call"  // about to call, with the most it can cost
	AgentUsed  AgentEventKind = "used"  // what that call did cost
	AgentTool  AgentEventKind = "tool"  // a tool ran, with what the model was shown
	AgentEnded AgentEventKind = "ended" // the answer, or why there is none
)

// AgentEvent is one step of a run. Events are only added.
type AgentEvent struct {
	ID    string
	RunID string
	At    time.Time
	Kind  AgentEventKind
	Body  string // JSON; its shape depends on the kind
}

// AgentSettings is one saved version. Versions start at 1 and are never rewritten.
type AgentSettings struct {
	Version         int64
	SavedAt         time.Time
	MonthlyLimitUSD decimal.Decimal
}

type LearningEventKind string

const (
	LearningRead     LearningEventKind = "read"     // opened the explanation
	LearningAsked    LearningEventKind = "asked"    // asked the agent about it
	LearningAnswered LearningEventKind = "answered" // answered its question
)

// LearningEvent is one thing the user did with a lesson. Events are only added.
type LearningEvent struct {
	ID    string
	Topic string
	At    time.Time
	Kind  LearningEventKind
	Body  string // JSON; empty unless answered
}
