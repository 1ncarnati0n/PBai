package domain

import (
	"time"

	"github.com/shopspring/decimal"
)

// Quote is the last trade and the official close it is compared with.
type Quote struct {
	Market   Market
	Code     string
	Last     decimal.Decimal
	TradedAt *time.Time // nil when the provider gives no trade time
	// PrevClose is the regular-session close of the trading day before
	// TradedAt's. Nil when unknown, as on a first listing day.
	PrevClose *decimal.Decimal
}
