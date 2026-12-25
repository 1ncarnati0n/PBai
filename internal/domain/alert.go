package domain

import (
	"time"

	"github.com/shopspring/decimal"
)

type AlertKind string

const (
	AlertDrawdown      AlertKind = "drawdown"      // far below the highest point on record
	AlertRiskCap       AlertKind = "risk_cap"      // more risky assets than the principles allow
	AlertConcentration AlertKind = "concentration" // one underlying above the user's limit
	AlertDrift         AlertKind = "drift"         // a share outside the band around its target
	AlertCapture       AlertKind = "capture"       // the daily record failed or is incomplete
	AlertStrategy      AlertKind = "strategy"      // a strategy asks for something: a change, a review, a decision
)

// Alert is one thing the server noticed. It stays open until the thing is over.
type Alert struct {
	ID        string     `json:"id"`
	AccountID string     `json:"accountId" doc:"Empty when it is not about one account"`
	Kind      AlertKind  `json:"kind" enum:"drawdown,risk_cap,concentration,drift,capture,strategy"`
	Subject   string     `json:"subject" doc:"What within the kind, such as an underlying's id; may be empty"`
	Message   string     `json:"message" doc:"The figures as they were when it opened"`
	OpenedAt  time.Time  `json:"openedAt"`
	ClosedAt  *time.Time `json:"closedAt" nullable:"true" doc:"When it was over; null while it goes on"`
	ReadAt    *time.Time `json:"readAt" nullable:"true"`
}

// RiskRequest is a change that adds risk, asked for during a fall.
type RiskRequest struct {
	ID          string
	Subject     string
	Level       *decimal.Decimal // nil when it could not be computed
	RequestedAt time.Time
}
