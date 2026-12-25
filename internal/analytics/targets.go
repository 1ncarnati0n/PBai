package analytics

import (
	"cmp"
	"slices"
	"strings"

	"github.com/shopspring/decimal"

	"github.com/1ncarnati0n/PBai_backEnd/internal/classify"
	"github.com/1ncarnati0n/PBai_backEnd/internal/domain"
)

type DriftState string

const (
	DriftWithin DriftState = "within"
	DriftOver   DriftState = "over"
	DriftUnder  DriftState = "under"
)

// DriftLine is one target, or something held without one (target 0).
type DriftLine struct {
	ID         string           `json:"id"`
	Label      string           `json:"label" doc:"Empty for cash"`
	Targeted   bool             `json:"targeted" doc:"False for what is held but not in the targets"`
	TargetPct  decimal.Decimal  `json:"targetPct"`
	ValueKRW   decimal.Decimal  `json:"valueKrw"`
	CurrentPct decimal.Decimal  `json:"currentPct"`
	DriftPct   decimal.Decimal  `json:"driftPct" doc:"currentPct - targetPct, in percentage points"`
	State      DriftState       `json:"state" enum:"within,over,under" doc:"Exactly at the band is within"`
	GrossPct   *decimal.Decimal `json:"grossPct" nullable:"true" doc:"The same with leverage counted; differs from currentPct with leveraged funds. Null when a factor is unknown"`
}

// ComputeDrift needs a known cash balance. Targets come first in the user's
// order, then what is held without a target, largest first.
func ComputeDrift(t domain.Targets, u Underlyings, cash, total decimal.Decimal) []DriftLine {
	line := func(id string, target decimal.Decimal, targeted bool) DriftLine {
		l := DriftLine{ID: id, Targeted: targeted, TargetPct: target, State: DriftWithin}
		if id == domain.TargetCash {
			l.ValueKRW, l.GrossPct = cash, ptr(pct(cash, total))
		} else {
			_, l.Label, _ = strings.Cut(id, ":")
			if i := slices.IndexFunc(u.Choices, func(c classify.Asset) bool { return c.ID == id }); i >= 0 {
				l.Label = u.Choices[i].Label
			}
			if i := slices.IndexFunc(u.Groups, func(g UnderlyingGroup) bool { return g.ID == id }); i >= 0 {
				l.Label, l.ValueKRW, l.GrossPct = u.Groups[i].Label, u.Groups[i].ValueKRW, u.Groups[i].GrossPct
			} else {
				l.GrossPct = &decimal.Zero
			}
		}
		l.CurrentPct = pct(l.ValueKRW, total)
		l.DriftPct = l.CurrentPct.Sub(target)
		if l.DriftPct.Abs().GreaterThan(t.BandPct) {
			l.State = DriftOver
			if l.DriftPct.IsNegative() {
				l.State = DriftUnder
			}
		}
		return l
	}
	out, seen := []DriftLine{}, map[string]bool{}
	for _, x := range t.Lines {
		seen[x.ID] = true
		out = append(out, line(x.ID, x.Pct, true))
	}
	var rest []DriftLine
	for _, g := range u.Groups {
		if !seen[g.ID] {
			rest = append(rest, line(g.ID, decimal.Zero, false))
		}
	}
	if !seen[domain.TargetCash] && cash.IsPositive() {
		rest = append(rest, line(domain.TargetCash, decimal.Zero, false))
	}
	slices.SortFunc(rest, func(a, b DriftLine) int { return cmp.Or(b.ValueKRW.Cmp(a.ValueKRW), cmp.Compare(a.ID, b.ID)) })
	return append(out, rest...)
}

// Contribution splits money over what is short of its target. It never sells.
type Contribution struct {
	Buys        []Buy           `json:"buys" doc:"Largest first; empty when everything stays in cash"`
	CashKRW     decimal.Decimal `json:"cashKrw" doc:"What stays in cash: its own shortfall, heldBackKrw and the odd won"`
	HeldBackKRW decimal.Decimal `json:"heldBackKrw" doc:"Part of cashKrw that buying would have put above the cap on risky assets"`
}

type Buy struct {
	ID        string          `json:"id"`
	Label     string          `json:"label"`
	AmountKRW decimal.Decimal `json:"amountKrw"`
	TargetPct decimal.Decimal `json:"targetPct"`
	BeforePct decimal.Decimal `json:"beforePct"`
	AfterPct  decimal.Decimal `json:"afterPct" doc:"Share once bought, prices unchanged and before costs"`
}

// SplitContribution gives each line below its target a part of amount in
// proportion to its shortfall in won, so no line is bought above its target.
// fromCash: the amount is already in the account's cash; otherwise it is new
// money on top of total. room is how much more may go into risky assets; nil
// when no cap is known.
func SplitContribution(lines []DriftLine, total, amount decimal.Decimal, fromCash bool, room *decimal.Decimal) Contribution {
	after := total
	if !fromCash {
		after = total.Add(amount)
	}
	short := make([]decimal.Decimal, len(lines))
	var all decimal.Decimal
	for i, l := range lines {
		value := l.ValueKRW
		if fromCash && l.ID == domain.TargetCash {
			value = value.Sub(amount)
		}
		short[i] = decimal.Max(decimal.Zero, after.Mul(l.TargetPct).Div(hundred).Sub(value))
		all = all.Add(short[i])
	}
	c := Contribution{Buys: []Buy{}, CashKRW: amount}
	if !all.IsPositive() {
		return c
	}
	var risky decimal.Decimal
	for i, l := range lines {
		if l.ID != domain.TargetCash {
			risky = risky.Add(amount.Mul(short[i]).Div(all))
		}
	}
	scale := func(v decimal.Decimal) decimal.Decimal { return v.Floor() }
	if room != nil && risky.GreaterThan(*room) {
		allowed := decimal.Max(decimal.Zero, *room)
		c.HeldBackKRW = risky.Sub(allowed).Floor()
		scale = func(v decimal.Decimal) decimal.Decimal { return v.Mul(allowed).Div(risky).Floor() }
	}
	for i, l := range lines {
		if l.ID == domain.TargetCash {
			continue
		}
		buy := scale(amount.Mul(short[i]).Div(all))
		if !buy.IsPositive() {
			continue
		}
		c.CashKRW = c.CashKRW.Sub(buy)
		c.Buys = append(c.Buys, Buy{ID: l.ID, Label: l.Label, AmountKRW: buy, TargetPct: l.TargetPct, BeforePct: l.CurrentPct, AfterPct: pct(l.ValueKRW.Add(buy), after)})
	}
	slices.SortStableFunc(c.Buys, func(a, b Buy) int { return b.AmountKRW.Cmp(a.AmountKRW) })
	return c
}
