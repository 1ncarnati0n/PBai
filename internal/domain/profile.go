package domain

import "time"

// Profile is what the user says about themselves. It stays in this server's database.
type Profile struct {
	Name       string     `json:"name" maxLength:"40" doc:"How to address the user; may be empty"`
	BirthYear  *int       `json:"birthYear" nullable:"true" doc:"Null when not given"`
	IncomeBand IncomeBand `json:"incomeBand" enum:"unknown,low,high" doc:"Yearly gross pay: low is up to 55 million won, which raises the pension tax credit"`
}

type IncomeBand string

const (
	IncomeUnknown IncomeBand = "unknown"
	IncomeLow     IncomeBand = "low"
	IncomeHigh    IncomeBand = "high"
)

// ProfileRevision is one saved version. Versions start at 1 and are never rewritten.
type ProfileRevision struct {
	Version int64
	SavedAt time.Time
	Profile Profile
}
