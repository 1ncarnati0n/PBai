package domain

import (
	"time"

	"github.com/shopspring/decimal"
)

// Principles are the user's own investment rules (투자 원칙). One set covers the
// person, not one brokerage account. Nil and "unknown" mean not answered yet,
// which is never read as zero or as "none".
type Principles struct {
	MonthlyEssentialKRW *decimal.Decimal `json:"monthlyEssentialKrw" nullable:"true" pattern:"^[0-9]{1,14}$" doc:"Essential living costs per month"`
	EmergencyMonths     int              `json:"emergencyMonths" minimum:"0" maximum:"60"`
	NearTermGoalsKRW    *decimal.Decimal `json:"nearTermGoalsKrw" nullable:"true" pattern:"^[0-9]{1,14}$" doc:"Money that must be spent within three years"`

	MaxLossKRW       *decimal.Decimal `json:"maxLossKrw" nullable:"true" pattern:"^[0-9]{1,14}$" doc:"The loss in won the user can live with in a crash"`
	CrashPct         decimal.Decimal  `json:"crashPct" pattern:"^[0-9]{1,3}([.][0-9]{1,2})?$" doc:"Assumed fall of risky assets in a crash, in percent"`
	ConfirmCapRaises bool             `json:"confirmCapRaises" doc:"Ask before saving anything that raises the cap on risky assets"`

	DrawdownAlertPct *decimal.Decimal `json:"drawdownAlertPct,omitempty" nullable:"true" pattern:"^[0-9]{1,2}([.][0-9]{1,2})?$" doc:"Tell the user when the account is this far below its highest point, in percent. Null or absent: 10"`

	SatelliteMaxPct decimal.Decimal `json:"satelliteMaxPct" pattern:"^[0-9]{1,3}([.][0-9]{1,2})?$" doc:"Largest share for rule-based active strategies, in percent"`

	OutsideAccounts []OutsideAccount `json:"outsideAccounts" minItems:"4" maxItems:"4" doc:"One entry per kind; the provider does not report these"`

	StrategyAutomation     StrategyAutomation `json:"strategyAutomation" enum:"propose,backtest,paper" doc:"The last step the system takes by itself. Applying a strategy always needs approval"`
	StrategyIntervalMonths int                `json:"strategyIntervalMonths" enum:"3,6,12" doc:"How often a change of strategy is decided"`
}

type OutsideKind string

const (
	OutsideISA            OutsideKind = "isa"
	OutsidePensionSavings OutsideKind = "pension_savings"
	OutsideIRP            OutsideKind = "irp"
	OutsideOther          OutsideKind = "other" // bank deposits and the like
)

var OutsideKinds = []OutsideKind{OutsideISA, OutsidePensionSavings, OutsideIRP, OutsideOther}

type Held string

const (
	HeldUnknown Held = "unknown"
	HeldNone    Held = "none"
	HeldYes     Held = "yes"
)

// OutsideAccount is money the user reports by hand. Amounts count only when Held is yes.
type OutsideAccount struct {
	Kind           OutsideKind      `json:"kind" enum:"isa,pension_savings,irp,other"`
	Held           Held             `json:"held" enum:"unknown,none,yes"`
	TotalKRW       *decimal.Decimal `json:"totalKrw" nullable:"true" pattern:"^[0-9]{1,14}$"`
	RiskyKRW       *decimal.Decimal `json:"riskyKrw" nullable:"true" pattern:"^[0-9]{1,14}$" doc:"The part of totalKrw in shares, equity funds and the like"`
	ContributedKRW *decimal.Decimal `json:"contributedKrw" nullable:"true" pattern:"^[0-9]{1,14}$" doc:"Paid in during the calendar year of asOf"`
	AsOf           string           `json:"asOf" pattern:"^([0-9]{4}-[0-9]{2}-[0-9]{2})?$" doc:"Date the amounts were true; empty when none were given"`
	NeededBefore55 Held             `json:"neededBefore55" enum:"unknown,none,yes" doc:"Pension accounts: whether any of it is needed before age 55 (none = no)"`
}

type StrategyAutomation string

const (
	AutoPropose  StrategyAutomation = "propose"
	AutoBacktest StrategyAutomation = "backtest"
	AutoPaper    StrategyAutomation = "paper"
)

// DrawdownAlert is the fall that opens an alert. Versions saved before the
// setting existed use the suggested value.
func (p Principles) DrawdownAlert() decimal.Decimal {
	if p.DrawdownAlertPct == nil {
		return decimal.NewFromInt(10)
	}
	return *p.DrawdownAlertPct
}

// PrinciplesRevision is one saved version. Versions start at 1 and are never rewritten.
type PrinciplesRevision struct {
	Version    int64      `json:"version"`
	SavedAt    time.Time  `json:"savedAt"`
	Principles Principles `json:"principles"`
}

// DefaultPrinciples are the suggested starting values. Amounts stay empty.
func DefaultPrinciples() Principles {
	p := Principles{
		EmergencyMonths: 3, CrashPct: decimal.NewFromInt(50), ConfirmCapRaises: true,
		StrategyAutomation: AutoPaper, StrategyIntervalMonths: 12,
	}
	for _, k := range OutsideKinds {
		p.OutsideAccounts = append(p.OutsideAccounts, OutsideAccount{Kind: k, Held: HeldUnknown, NeededBefore55: HeldUnknown})
	}
	return p
}
