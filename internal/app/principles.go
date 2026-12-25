package app

import (
	"context"
	_ "embed"
	"encoding/json"
	"errors"
	"fmt"
	"strings"
	"time"

	"github.com/shopspring/decimal"

	"github.com/1ncarnati0n/PBai_backEnd/internal/analytics"
	"github.com/1ncarnati0n/PBai_backEnd/internal/domain"
)

var (
	// ErrConflict: someone saved another version since the caller read it.
	ErrConflict = domain.ErrConflict
	// ErrNeedsConfirmation: the change raises the risk cap and the user has not agreed to it.
	ErrNeedsConfirmation = errors.New("확인이 필요합니다")
)

// PrinciplesStore keeps every version. Reads list the newest first.
type PrinciplesStore interface {
	CoolingStore
	AddPrinciples(ctx context.Context, r domain.PrinciplesRevision) error
	PrinciplesHistory(ctx context.Context) ([]domain.PrinciplesRevision, error)
}

type PrinciplesView struct {
	Version            int64             `json:"version" doc:"0 when nothing is saved yet and principles holds the suggested values"`
	SavedAt            *time.Time        `json:"savedAt" nullable:"true"`
	Principles         domain.Principles `json:"principles"`
	Assessment         Assessment        `json:"assessment"`
	StrategyUpdatesRun bool              `json:"strategyUpdatesRun" doc:"Whether the server acts on the strategy settings yet"`
}

// Assessment is what the principles mean for the assets known now.
type Assessment struct {
	Decision Decision           `json:"decision" doc:"withheld: riskCap is absent and reason says what is missing"`
	RiskCap  *analytics.RiskCap `json:"riskCap,omitempty" doc:"Absent when withheld"`
	TaxRooms []TaxRoom          `json:"taxRooms" doc:"What can still be paid in this year; empty without such accounts"`
}

type TaxRoom struct {
	ID        string           `json:"id" enum:"pension_savings,pension_total,isa"`
	LimitKRW  decimal.Decimal  `json:"limitKrw"`
	RoomKRW   *decimal.Decimal `json:"roomKrw" nullable:"true" doc:"Null when this year's payments are not known"`
	Reason    string           `json:"reason" doc:"Why roomKrw is null; empty otherwise"`
	CheckedOn string           `json:"checkedOn" doc:"When the limit was checked against the law"`
}

// taxLimits are dated rows, newest last: tax rules change, so none sit in code.
type taxLimits struct {
	From                 string
	CheckedOn            string
	PensionSavingsCredit decimal.Decimal
	PensionCredit        decimal.Decimal
	IsaYearly            decimal.Decimal
	PensionAge           int
	PensionCreditPctLow  decimal.Decimal // gross pay up to 55 million won; local tax included
	PensionCreditPctHigh decimal.Decimal
}

//go:embed taxlimits.json
var taxLimitsJSON []byte

var taxTable = func() []taxLimits {
	var t []taxLimits
	if err := json.Unmarshal(taxLimitsJSON, &t); err != nil {
		panic("taxlimits.json: " + err.Error())
	}
	return t
}()

// taxLimitsOn is the row in force at t, nil before the first.
func taxLimitsOn(t time.Time) *taxLimits {
	day := t.In(korea).Format(time.DateOnly)
	var in *taxLimits
	for i := range taxTable {
		if taxTable[i].From <= day {
			in = &taxTable[i]
		}
	}
	return in
}

var (
	korea = time.FixedZone("KST", 9*60*60)
	// maxKRW catches a slipped finger, not a rich user: ten trillion won.
	maxKRW = decimal.NewFromInt(10_000_000_000_000)
)

type Principles struct {
	store     PrinciplesStore
	portfolio *Portfolio
	now       func() time.Time
}

func NewPrinciples(s PrinciplesStore, p *Portfolio) *Principles {
	return &Principles{store: s, portfolio: p, now: time.Now}
}

// Get reads the newest version, or the suggested values when none is saved. It never calls the provider.
func (s *Principles) Get(ctx context.Context) (PrinciplesView, error) {
	history, err := s.store.PrinciplesHistory(ctx)
	if err != nil {
		return PrinciplesView{}, err
	}
	v := PrinciplesView{Principles: domain.DefaultPrinciples(), StrategyUpdatesRun: true}
	if len(history) > 0 {
		r := history[0]
		v.Version, v.SavedAt, v.Principles = r.Version, &r.SavedAt, r.Principles
	}
	v.Assessment, err = s.Assess(ctx, v.Principles)
	return v, err
}

// with is the assessment of the saved principles once deposit has been added as
// cash. Before the first save there is no cap: suggested values are not the user's.
func (s *Principles) with(ctx context.Context, deposit decimal.Decimal) (Assessment, error) {
	history, err := s.store.PrinciplesHistory(ctx)
	if err != nil {
		return Assessment{}, err
	}
	if len(history) == 0 {
		return Assessment{Decision: Decision{State: Withheld, Reason: "투자 원칙을 아직 정하지 않아 위험자산 상한을 모릅니다"}}, nil
	}
	b, err := s.brokerage(ctx)
	if err != nil {
		return Assessment{}, err
	}
	b.total = b.total.Add(deposit)
	return s.assess(history[0].Principles, b), nil
}

func (s *Principles) History(ctx context.Context) ([]domain.PrinciplesRevision, error) {
	return s.store.PrinciplesHistory(ctx)
}

// Assess computes what p would mean. It saves nothing.
func (s *Principles) Assess(ctx context.Context, p domain.Principles) (Assessment, error) {
	if err := s.check(p); err != nil {
		return Assessment{}, err
	}
	b, err := s.brokerage(ctx)
	if err != nil {
		return Assessment{}, err
	}
	return s.assess(p, b), nil
}

// Save adds a version on top of base, the version the caller edited. A change
// that raises the risk cap is refused until confirmed.
func (s *Principles) Save(ctx context.Context, base int64, p domain.Principles, confirmed bool) (PrinciplesView, error) {
	if err := s.check(p); err != nil {
		return PrinciplesView{}, err
	}
	history, err := s.store.PrinciplesHistory(ctx)
	if err != nil {
		return PrinciplesView{}, err
	}
	var latest int64
	if len(history) > 0 {
		latest = history[0].Version
	}
	if base != latest {
		return PrinciplesView{}, ErrConflict
	}
	b, err := s.brokerage(ctx)
	if err != nil {
		return PrinciplesView{}, err
	}
	if !confirmed {
		if err := s.checkRaise(history, p, b); err != nil {
			return PrinciplesView{}, err
		}
	}
	if err := s.checkFall(ctx, history, p, b); err != nil {
		return PrinciplesView{}, err
	}
	r := domain.PrinciplesRevision{Version: base + 1, SavedAt: s.now().UTC(), Principles: p}
	if err := s.store.AddPrinciples(ctx, r); err != nil {
		return PrinciplesView{}, err
	}
	return PrinciplesView{StrategyUpdatesRun: true, Version: r.Version, SavedAt: &r.SavedAt, Principles: p, Assessment: s.assess(p, b)}, nil
}

// drawdownAlert is the fall that opens an alert, suggested until something is saved.
func (s *Principles) drawdownAlert(ctx context.Context) (decimal.Decimal, error) {
	history, err := s.store.PrinciplesHistory(ctx)
	if err != nil || len(history) == 0 {
		return domain.DefaultPrinciples().DrawdownAlert(), err
	}
	return history[0].Principles.DrawdownAlert(), nil
}

// checkRaise asks for a confirmation, unless the user has turned that off.
func (s *Principles) checkRaise(history []domain.PrinciplesRevision, p domain.Principles, b brokerage) error {
	if len(history) == 0 || !history[0].Principles.ConfirmCapRaises {
		return nil
	}
	if !p.ConfirmCapRaises {
		return fmt.Errorf("%w: 상한을 올릴 때 묻지 않도록 바꿉니다", ErrNeedsConfirmation)
	}
	if what, _ := s.raised(history, p, b); what != "" {
		return fmt.Errorf("%w: %s", ErrNeedsConfirmation, what)
	}
	return nil
}

// checkFall holds back a raised cap, or a later warning, while the account is falling.
func (s *Principles) checkFall(ctx context.Context, history []domain.PrinciplesRevision, p domain.Principles, b brokerage) error {
	if len(history) == 0 {
		return nil
	}
	if what, level := s.raised(history, p, b); what != "" {
		if err := cool(ctx, s.store, s.now(), "principles.cap", level); err != nil {
			return err
		}
	}
	if next := p.DrawdownAlert(); next.GreaterThan(history[0].Principles.DrawdownAlert()) {
		return cool(ctx, s.store, s.now(), "principles.drawdown_alert", &next)
	}
	return nil
}

// raised says how p raises the risk cap, "" when it does not, and the new cap
// when it can be computed. It compares p with the last version that had a cap,
// so that blanking a field and filling it again does not slip past. Both are
// computed on p's accounts: only the rules are compared, not a changed balance.
func (s *Principles) raised(history []domain.PrinciplesRevision, p domain.Principles, b brokerage) (string, *decimal.Decimal) {
	next := s.assess(p, b).RiskCap
	if next == nil {
		if loosened(history[0].Principles, p) {
			return "지금은 상한을 계산할 수 없지만, 상한이 올라가는 쪽으로 기준을 바꿉니다", nil
		}
		return "", nil
	}
	for _, r := range history {
		old := r.Principles
		old.OutsideAccounts = p.OutsideAccounts
		prev := s.assess(old, b).RiskCap
		if prev == nil {
			continue
		}
		if next.CapPct.GreaterThan(prev.CapPct) {
			return fmt.Sprintf("위험자산 상한이 %s%%에서 %s%%로 올라갑니다", prev.CapPct, next.CapPct), &next.CapPct
		}
		return "", nil
	}
	return "", nil
}

// loosened: some rule moved in the direction that raises the cap. It decides
// only when the cap itself cannot be computed. A blanked floor is not looser:
// it withholds the cap until it is filled in again.
func loosened(old, p domain.Principles) bool {
	lower := func(a, b *decimal.Decimal) bool { return a != nil && b != nil && b.LessThan(*a) }
	return p.EmergencyMonths < old.EmergencyMonths || p.CrashPct.LessThan(old.CrashPct) ||
		lower(old.MonthlyEssentialKRW, p.MonthlyEssentialKRW) || lower(old.NearTermGoalsKRW, p.NearTermGoalsKRW) ||
		old.MaxLossKRW != nil && (p.MaxLossKRW == nil || lower(p.MaxLossKRW, old.MaxLossKRW))
}

// brokerage is what the provider's accounts hold, from stored snapshots.
type brokerage struct {
	total, risky decimal.Decimal
	missing      []string // why the sums cannot be used
	estimated    []string // why they are only estimates
}

func (s *Principles) brokerage(ctx context.Context) (brokerage, error) {
	var b brokerage
	accounts, err := s.portfolio.store.Accounts(ctx)
	if err != nil {
		return b, err
	}
	if len(accounts) == 0 {
		b.missing = append(b.missing, "증권 계좌를 아직 읽지 못했습니다")
	}
	for _, a := range accounts {
		v, err := s.portfolio.Latest(ctx, a.ID)
		if errors.Is(err, ErrNotFound) {
			b.missing = append(b.missing, "증권 계좌를 아직 읽지 못했습니다")
			continue
		}
		if err != nil {
			return b, err
		}
		b.missing = append(b.missing, v.Quality.CashNotices()...)
		b.estimated = append(b.estimated, v.Quality.FxNotices()...)
		b.total = b.total.Add(v.TotalKRW)
		for _, h := range v.Holdings {
			b.risky = b.risky.Add(h.EvaluationKRW)
		}
	}
	return b, nil
}

var outsideNames = map[domain.OutsideKind]string{
	domain.OutsideISA: "ISA", domain.OutsidePensionSavings: "연금저축", domain.OutsideIRP: "IRP", domain.OutsideOther: "은행 예금 등",
}

func (s *Principles) assess(p domain.Principles, b brokerage) Assessment {
	out := Assessment{TaxRooms: s.taxRooms(p)}
	missing, estimated := append([]string{}, b.missing...), append([]string{}, b.estimated...)
	if p.MonthlyEssentialKRW == nil {
		missing = append(missing, "월 필수 생활비를 입력하세요")
	}
	if p.NearTermGoalsKRW == nil {
		missing = append(missing, "3년 안에 쓸 돈을 입력하세요. 없으면 0을 넣으세요")
	}
	assets, risky := b.total, b.risky
	for _, a := range p.OutsideAccounts {
		switch {
		case a.Held == domain.HeldNone:
		case a.Held == domain.HeldUnknown:
			missing = append(missing, outsideNames[a.Kind]+": 있는지 없는지 고르세요")
		case a.TotalKRW == nil || a.RiskyKRW == nil:
			missing = append(missing, outsideNames[a.Kind]+": 총액과 위험자산 금액을 입력하세요")
		default:
			assets, risky = assets.Add(*a.TotalKRW), risky.Add(*a.RiskyKRW)
		}
	}
	if len(missing) == 0 && !assets.IsPositive() {
		missing = append(missing, "금융자산이 0원이라 비율을 계산할 수 없습니다")
	}
	if len(missing) > 0 {
		out.Decision = Decision{State: Withheld, Reason: strings.Join(missing, "\n")}
		return out
	}
	if p.MaxLossKRW == nil {
		estimated = append(estimated, "감당할 손실액이 없어 떼어 둘 돈만으로 계산했습니다")
	}
	out.Decision = Decision{State: Allowed}
	if len(estimated) > 0 {
		out.Decision = Decision{State: Estimated, Reason: strings.Join(estimated, "\n")}
	}
	c := analytics.ComputeRiskCap(p, assets, risky)
	out.RiskCap = &c
	return out
}

// taxRooms says how much of this year's limits is left. The ISA figure leaves
// out unused room carried over from earlier years, which PBai does not know.
func (s *Principles) taxRooms(p domain.Principles) []TaxRoom {
	rooms := []TaxRoom{}
	today := s.now().In(korea).Format(time.DateOnly)
	limits := taxLimitsOn(s.now())
	if limits == nil {
		return rooms
	}
	accounts := map[domain.OutsideKind]domain.OutsideAccount{}
	for _, a := range p.OutsideAccounts {
		accounts[a.Kind] = a
	}
	// paid returns the year's payments, or why they are not known.
	paid := func(kinds ...domain.OutsideKind) (decimal.Decimal, string) {
		sum := decimal.Zero
		for _, k := range kinds {
			a := accounts[k]
			switch {
			case a.Held == domain.HeldNone:
			case a.Held == domain.HeldUnknown:
				return sum, outsideNames[k] + "이(가) 있는지 고르세요"
			case a.ContributedKRW == nil:
				return sum, outsideNames[k] + "에 올해 넣은 금액을 입력하세요"
			case !strings.HasPrefix(a.AsOf, today[:4]):
				return sum, outsideNames[k] + "의 납입액이 올해 값이 아닙니다"
			default:
				sum = sum.Add(*a.ContributedKRW)
			}
		}
		return sum, ""
	}
	room := func(id string, limit, used decimal.Decimal, reason string) TaxRoom {
		r := TaxRoom{ID: id, LimitKRW: limit, Reason: reason, CheckedOn: limits.CheckedOn}
		if reason == "" {
			left := decimal.Max(decimal.Zero, limit.Sub(used))
			r.RoomKRW = &left
		}
		return r
	}
	savings, irp := accounts[domain.OutsidePensionSavings], accounts[domain.OutsideIRP]
	usedSavings, whySavings := paid(domain.OutsidePensionSavings)
	if savings.Held == domain.HeldYes {
		rooms = append(rooms, room("pension_savings", limits.PensionSavingsCredit, usedSavings, whySavings))
	}
	if savings.Held == domain.HeldYes || irp.Held == domain.HeldYes {
		usedIRP, why := paid(domain.OutsideIRP)
		if whySavings != "" {
			why = whySavings
		}
		// Pension savings count toward the joint limit only up to their own.
		used := decimal.Min(usedSavings, limits.PensionSavingsCredit).Add(usedIRP)
		rooms = append(rooms, room("pension_total", limits.PensionCredit, used, why))
	}
	if accounts[domain.OutsideISA].Held == domain.HeldYes {
		used, why := paid(domain.OutsideISA)
		rooms = append(rooms, room("isa", limits.IsaYearly, used, why))
	}
	return rooms
}

func (s *Principles) check(p domain.Principles) error {
	invalid := func(format string, a ...any) error {
		return fmt.Errorf("%w: "+format, append([]any{ErrInvalid}, a...)...)
	}
	money := func(name string, v *decimal.Decimal) error {
		if v != nil && (v.IsNegative() || v.GreaterThan(maxKRW) || !v.IsInteger()) {
			return invalid("%s은(는) 0 이상의 원 단위 금액이어야 합니다", name)
		}
		return nil
	}
	for name, v := range map[string]*decimal.Decimal{
		"월 필수 생활비": p.MonthlyEssentialKRW, "3년 안에 쓸 돈": p.NearTermGoalsKRW, "감당할 손실액": p.MaxLossKRW,
	} {
		if err := money(name, v); err != nil {
			return err
		}
	}
	hundred := decimal.NewFromInt(100)
	if p.CrashPct.LessThan(decimal.NewFromInt(10)) || p.CrashPct.GreaterThan(hundred) {
		return invalid("가정 급락률은 10%% 이상 100%% 이하여야 합니다")
	}
	if d := p.DrawdownAlert(); d.LessThan(decimal.NewFromInt(3)) || d.GreaterThan(decimal.NewFromInt(50)) {
		return invalid("낙폭 알림 기준은 3%% 이상 50%% 이하여야 합니다")
	}
	if p.SatelliteMaxPct.IsNegative() || p.SatelliteMaxPct.GreaterThan(hundred) {
		return invalid("적극적 투자 최대 비중은 0%% 이상 100%% 이하여야 합니다")
	}
	today := s.now().In(korea).Format(time.DateOnly)
	seen := map[domain.OutsideKind]bool{}
	for _, a := range p.OutsideAccounts {
		name := outsideNames[a.Kind]
		if name == "" || seen[a.Kind] {
			return invalid("계좌 종류마다 한 항목이어야 합니다")
		}
		seen[a.Kind] = true
		for what, v := range map[string]*decimal.Decimal{"총액": a.TotalKRW, "위험자산": a.RiskyKRW, "올해 납입액": a.ContributedKRW} {
			if err := money(name+" "+what, v); err != nil {
				return err
			}
		}
		if a.TotalKRW != nil && a.RiskyKRW != nil && a.RiskyKRW.GreaterThan(*a.TotalKRW) {
			return invalid("%s 위험자산이 총액보다 많습니다", name)
		}
		if a.AsOf == "" {
			if a.Held == domain.HeldYes && (a.TotalKRW != nil || a.ContributedKRW != nil) {
				return invalid("%s 금액의 기준일을 입력하세요", name)
			}
			continue
		}
		if _, err := time.Parse(time.DateOnly, a.AsOf); err != nil || a.AsOf > today {
			return invalid("%s 기준일이 올바르지 않습니다", name)
		}
	}
	if len(seen) != len(domain.OutsideKinds) {
		return invalid("계좌 종류마다 한 항목이어야 합니다")
	}
	return nil
}
