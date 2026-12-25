package domain

import (
	"time"

	"github.com/shopspring/decimal"
)

type TransactionType string

const (
	TxBuy         TransactionType = "buy"
	TxSell        TransactionType = "sell"
	TxSecurityIn  TransactionType = "security_in"  // moved in from elsewhere, stock dividends
	TxSecurityOut TransactionType = "security_out" // moved out, option expiry
	TxDeposit     TransactionType = "deposit"
	TxWithdrawal  TransactionType = "withdrawal"
	TxExchangeIn  TransactionType = "exchange_in" // one exchange is two rows, one per currency
	TxExchangeOut TransactionType = "exchange_out"
	TxDividend    TransactionType = "dividend"
	TxInterest    TransactionType = "interest"
	TxFee         TransactionType = "fee"
	TxOther       TransactionType = "other" // a kind the provider added since
)

// Transaction is one line of the account's record as the provider gives it.
// Amounts are in Currency and carry no sign: Type says the direction, and
// Cancelled reverses it. The provider gives no ID, and a cancelled original
// disappears, so rows are read again rather than stored.
type Transaction struct {
	Type       TransactionType
	Market     Market
	Currency   Currency
	Code       string // empty for cash and for bonds
	ISIN       string
	AssetClass string // STOCK, BOND, OPTION; empty when no security is involved
	Quantity   *decimal.Decimal
	Price      *decimal.Decimal
	Net        *decimal.Decimal // after commission and tax; nil for securities moved in or out
	Commission decimal.Decimal
	Tax        decimal.Decimal
	Rate       *decimal.Decimal // won per dollar on that day; settled dollar rows only
	Date       string           // settlement day in Korea, expected when not settled
	Settled    bool
	At         *time.Time // when it was booked; nil when not settled
	Cancelled  bool
}

// Commission is the account's trading fee in one market.
type Commission struct {
	Market  Market          `json:"market" enum:"KR,US"`
	RatePct decimal.Decimal `json:"ratePct"`
	Until   string          `json:"until" doc:"Last day it applies; empty when open-ended"`
}
