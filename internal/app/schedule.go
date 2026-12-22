package app

import "time"

// DailyCaptureStatus says whether the server records the account by itself.
type DailyCaptureStatus struct {
	Enabled  bool        `json:"enabled"`
	At       string      `json:"at" doc:"HH:MM in timeZone; empty when disabled"`
	TimeZone string      `json:"timeZone"`
	Next     *time.Time  `json:"next,omitempty"`
	Last     *CaptureRun `json:"last,omitempty" doc:"The latest run since the server started; runs are not stored"`
}

type CaptureRun struct {
	At       time.Time `json:"at"`
	State    string    `json:"state" enum:"ok,incomplete,failed" doc:"incomplete: recorded, but cash or the rate is missing"`
	Detail   string    `json:"detail" doc:"Why it is not ok; never provider text"`
	Attempts int       `json:"attempts"`
}
