package app

import (
	"fmt"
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

func allow() Decision                 { return Decision{State: Allowed} }
func estimate(reason string) Decision { return Decision{State: Estimated, Reason: reason} }
func withhold(reason string) Decision { return Decision{State: Withheld, Reason: reason} }

// cashReason is "USD 현금 빠짐" style text, empty when all cash is known.
func cashReason(q domain.DataQuality) string {
	var parts []string
	for _, c := range q.MissingCash {
		parts = append(parts, fmt.Sprintf("%s 현금 빠짐", c))
	}
	for _, c := range q.DuplicateCash {
		parts = append(parts, fmt.Sprintf("%s 현금 중복 항목", c))
	}
	return strings.Join(parts, ", ")
}

// fxReason is empty when the rate was fetched.
func fxReason(q domain.DataQuality) string {
	if q.FxEstimated {
		return "USD/KRW 추정 환율"
	}
	return ""
}

// Gate decides each feature's state from q. The single quality gate of the service layer.
func Gate(q domain.DataQuality) Gates {
	// TODO(human): map q to a Decision per feature with allow(), estimate(), withhold(),
	// cashReason(q) and fxReason(q). Until then everything is withheld (fail closed).
	no := withhold("관문 미구현")
	return Gates{ContributionGuidance: no, PeriodChange: no, RuleWarnings: no, CashPlans: no, StrategyRun: no}
}
