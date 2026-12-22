package domain

import "time"

// Security is one listed instrument.
type Security struct {
	Market   Market
	Code     string
	Name     string
	Exchange string // KOSPI, NASDAQ, ...
	Kind     string // STOCK, ETF, ... as the provider names it
}

// WatchItem is a security the user follows, held or not.
type WatchItem struct {
	Market  Market
	Code    string
	Name    string
	AddedAt time.Time
}
