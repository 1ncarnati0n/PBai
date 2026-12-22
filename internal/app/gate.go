package app

import (
	"slices"
	"strings"

	"github.com/1ncarnati0n/PBai_backEnd/internal/domain"
)

type GateState string

const (
	Allowed   GateState = "allowed"   // use as is
	Estimated GateState = "estimated" // show with an estimate mark; never save or confirm
	Withheld  GateState = "withheld"  // do not compute; show the reason
)

type Decision struct {
	State  GateState `json:"state" enum:"allowed,estimated,withheld"`
	Reason string    `json:"reason" doc:"Empty when allowed"`
}

// Gates says, per feature, what incomplete data may feed (ARCHITECTURE §2-3, §9-5).
// Every screen, plan and agent run reads this one decision; none re-derives it.
type Gates struct {
	ContributionGuidance Decision `json:"contributionGuidance" doc:"Monthly contribution split between tracks"`
	PeriodChange         Decision `json:"periodChange" doc:"Change against the prior snapshot"`
	RuleWarnings         Decision `json:"ruleWarnings" doc:"Concentration, cash floor and track drift warnings"`
	CashPlans            Decision `json:"cashPlans" doc:"Rebalancing plans that spend cash"`
	StrategyRun          Decision `json:"strategyRun" doc:"Period strategy generation (paid AI call)"`
}

// Gate decides each feature's state from q. The single quality gate of the service layer.
//
// Unknown cash withholds everything: totals and weights are partial, so even a
// warning, or its absence, could be wrong. An estimated rate withholds what
// would mix it with fetched rates (period change), hand out amounts to act on
// (contribution) or cost money (strategy); weight warnings and plan previews
// are shown as estimates.
//
// q covers one snapshot. Portfolio.Change asks for both of the snapshots it compares.
func Gate(q domain.DataQuality) Gates {
	cash, fx := q.CashNotices(), q.FxNotices()
	reason := strings.Join(slices.Concat(cash, fx), "\n")
	strict, lenient := Decision{State: Allowed}, Decision{State: Allowed}
	switch {
	case len(cash) > 0:
		strict = Decision{State: Withheld, Reason: reason}
		lenient = strict
	case len(fx) > 0:
		strict = Decision{State: Withheld, Reason: reason}
		lenient = Decision{State: Estimated, Reason: reason}
	}
	return Gates{
		ContributionGuidance: strict, PeriodChange: strict, StrategyRun: strict,
		RuleWarnings: lenient, CashPlans: lenient,
	}
}
