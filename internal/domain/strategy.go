package domain

import (
	"time"

	"github.com/shopspring/decimal"
)

// StrategyCard is what is written down before a strategy is judged. It is
// never edited: a changed card is another strategy.
type StrategyCard struct {
	Name           string          `json:"name" maxLength:"60"`
	Hypothesis     string          `json:"hypothesis" maxLength:"1000" doc:"Why it should work, in the user's words"`
	Reason         string          `json:"reason" enum:"goal,cost,defect,performance" doc:"Why it is considered now. Only a defect may be decided before the next date"`
	Evidence       string          `json:"evidence" maxLength:"2000" doc:"Where the idea comes from; may be empty. Nothing checks that a source written here exists"`
	CandidateID    string          `json:"candidateId,omitempty" maxLength:"64" doc:"The research candidate it came from, whose sources were checked"`
	Spec           BacktestSpec    `json:"spec"`
	MaxDrawdownPct decimal.Decimal `json:"maxDrawdownPct" pattern:"^[0-9]{1,3}([.][0-9]{1,2})?$" doc:"Dropped when the backtest fell further than this, after tax; in use it opens a review"`
	MaxLagPct      decimal.Decimal `json:"maxLagPct" pattern:"^[0-9]{1,2}([.][0-9]{1,2})?$" doc:"Dropped when the backtest earned this much less a year, in percentage points after tax, than the same weights left alone"`
	DropWhen       string          `json:"dropWhen" maxLength:"1000" doc:"Other reasons to drop it, judged by the user; may be empty"`
}

type Instrument struct {
	Asset  BacktestAsset `json:"asset" enum:"us_stock,exus_stock,us_bond,us_bill"`
	Market Market        `json:"market" enum:"KR,US"`
	Code   string        `json:"code"`
	Name   string        `json:"name"`
}

// Strategy is a registered card, with what was already known when it was written.
type Strategy struct {
	ID          string
	CreatedAt   time.Time
	Card        StrategyCard
	Instruments []Instrument // whose prices the paper run follows
	TriedBefore bool         // the same rules had been backtested already
	Tries       int          // different specs run by then
}

type StrategyEventKind string

const (
	StrategyTested   StrategyEventKind = "tested"
	StrategyPaper    StrategyEventKind = "paper"    // the paper run began
	StrategyDecision StrategyEventKind = "decision" // what a month end called for
	StrategyGap      StrategyEventKind = "gap"      // a day with a price missing
	StrategyRevised  StrategyEventKind = "revised"  // the provider changed a recorded day
	StrategyApproved StrategyEventKind = "approved"
	StrategyReverted StrategyEventKind = "reverted"
	StrategyDropped  StrategyEventKind = "dropped"
)

// StrategyEvent is one thing that happened to a strategy. Events are only
// added; where a strategy stands is read from them.
type StrategyEvent struct {
	ID         string
	StrategyID string
	At         time.Time
	Kind       StrategyEventKind
	Body       string // JSON; its shape depends on the kind
}

// PaperDay is one recorded trading day of a paper run.
type PaperDay struct {
	StrategyID string
	Date       string
	RecordedAt time.Time
	Levels     map[BacktestAsset]float64 // prices, joined to the ones recorded before
	Value      float64                   // 1 at the start
}
