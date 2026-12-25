package domain

import (
	"time"

	"github.com/shopspring/decimal"
)

type LineKind string

const (
	LineHorizontal LineKind = "horizontal" // one point; only its price counts
	LineTrend      LineKind = "trend"      // two points, earlier first
)

type LinePoint struct {
	Date  string // 2006-01-02
	Price decimal.Decimal
}

// ChartLine is one the user drew. Its prices are on the scale where the close
// of RefDate was RefClose.
type ChartLine struct {
	ID        string
	Market    Market
	Code      string
	Kind      LineKind
	Points    []LinePoint
	RefDate   string
	RefClose  decimal.Decimal
	CreatedAt time.Time
}
