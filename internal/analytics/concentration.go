package analytics

import (
	"github.com/shopspring/decimal"

	"github.com/1ncarnati0n/PBai_backEnd/internal/domain"
)

type ConcentrationState string

const (
	LimitsChecked  ConcentrationState = "checked"
	LimitsNone     ConcentrationState = "no_limits"
	LimitsWithheld ConcentrationState = "withheld"
)

// Concentration compares each underlying's gross exposure with the user's own
// limits. An empty breaches list means "within limits" only when state is
// checked and unchecked is empty.
type Concentration struct {
	State     ConcentrationState `json:"state" enum:"checked,no_limits,withheld" doc:"withheld: the data is too incomplete to judge; see gates.ruleWarnings"`
	Default   *decimal.Decimal   `json:"defaultLimitPct" nullable:"true" doc:"Limit for every underlying without its own; null when not set"`
	Limits    []OwnLimit         `json:"limits" doc:"Limits set for one underlying"`
	Breaches  []Breach           `json:"breaches" doc:"Largest exposure first"`
	Unchecked []UncheckedLimit   `json:"unchecked" doc:"Has a limit, but a holding's leverage is unknown"`
}

type OwnLimit struct {
	Underlying string          `json:"underlying"`
	MaxPct     decimal.Decimal `json:"maxPct"`
}

type Breach struct {
	Underlying string          `json:"underlying"`
	Label      string          `json:"label"`
	GrossPct   decimal.Decimal `json:"grossPct"`
	LimitPct   decimal.Decimal `json:"limitPct"`
	OverPct    decimal.Decimal `json:"overPct" doc:"grossPct - limitPct, in percentage points"`
}

type UncheckedLimit struct {
	Underlying string `json:"underlying"`
	Label      string `json:"label"`
}

// CheckConcentration judges nothing when withheld. Exposure exactly at the
// limit is within it. Gross is used, so a long and an inverse fund on one
// underlying do not cancel out.
func CheckConcentration(u Underlyings, limits map[string]decimal.Decimal, withheld bool) Concentration {
	c := Concentration{State: LimitsChecked, Limits: []OwnLimit{}, Breaches: []Breach{}, Unchecked: []UncheckedLimit{}}
	if d, ok := limits[domain.DefaultLimit]; ok {
		c.Default = &d
	}
	for _, x := range u.Choices { // in the order the user sees them
		if v, ok := limits[x.ID]; ok {
			c.Limits = append(c.Limits, OwnLimit{x.ID, v})
		}
	}
	switch {
	case c.Default == nil && len(c.Limits) == 0:
		c.State = LimitsNone
		return c
	case withheld:
		c.State = LimitsWithheld
		return c
	}
	for _, g := range u.Groups {
		limit, ok := limits[g.ID]
		if !ok {
			if c.Default == nil {
				continue
			}
			limit = *c.Default
		}
		switch {
		case g.GrossPct == nil:
			c.Unchecked = append(c.Unchecked, UncheckedLimit{g.ID, g.Label})
		case g.GrossPct.GreaterThan(limit):
			c.Breaches = append(c.Breaches, Breach{g.ID, g.Label, *g.GrossPct, limit, g.GrossPct.Sub(limit)})
		}
	}
	return c
}
