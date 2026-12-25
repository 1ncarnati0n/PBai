package domain

import (
	"errors"
	"time"
)

// Security is one listed instrument.
type Security struct {
	Market   Market
	Code     string
	Name     string
	Exchange string // KOSPI, NASDAQ, ...
	Kind     string // STOCK, ETF, ... as the provider names it
}

type WatchKey struct {
	Market Market
	Code   string
}

// WatchPlace is where an item goes: its group, or none when empty.
type WatchPlace struct {
	WatchKey
	Group string
}

// ErrStaleOrder means a new order does not name exactly the current items.
var ErrStaleOrder = errors.New("관심종목이 그사이 바뀌었습니다. 목록을 다시 읽고 옮겨 주세요")

// WatchItem is a security the user follows, held or not.
type WatchItem struct {
	Market  Market
	Code    string
	Name    string
	AddedAt time.Time
	Group   string // empty when in none
}
