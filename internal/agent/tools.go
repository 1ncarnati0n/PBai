package agent

import (
	"context"
	"errors"
	"fmt"
	"slices"
	"strings"
	"time"

	"github.com/shopspring/decimal"

	"github.com/1ncarnati0n/PBai_backEnd/internal/app"
	"github.com/1ncarnati0n/PBai_backEnd/internal/domain"
)

var korea = time.FixedZone("KST", 9*60*60)

// Sources are the services the tools read. The tools only ever read.
type Sources struct {
	Portfolio  *app.Portfolio
	Targets    *app.Targets
	Returns    *app.Returns
	Risk       *app.Risk
	Principles *app.Principles
	Alerts     *app.Alerts
	// The agent proposes and never judges: it cannot register, run or approve
	// anything, because it is not given a way to.
	Strategies interface {
		List(ctx context.Context) (app.StrategiesView, error)
	}
	Backtests interface {
		List(ctx context.Context) (app.BacktestsView, error)
	}
	Research *app.Research
	Learning *app.Learning
	Profiles *app.Profiles
}

type tool struct {
	spec  ToolSpec
	label string // for the screen
	run   func(ctx context.Context, s Sources, accountID string, args map[string]string, p *page) error
}

// page is what a tool shows the model: a line for each figure, with the ID to
// cite it by. Amounts have an ID and no value. Every way of adding to it keeps
// that, so no tool can let an amount out.
type page struct {
	b      strings.Builder
	f      *facts
	source string
	asOf   string
}

func (p *page) at(t time.Time) { p.asOf = t.In(korea).Format(time.DateOnly) }

func (p *page) fact(label, value string, amount bool) {
	p.f.allow(label)
	id := p.f.add(Fact{Label: label, Value: value, Amount: amount, Source: p.source, AsOf: p.asOf})
	if amount {
		value = "(금액, 번호로만 인용)"
	}
	fmt.Fprintf(&p.b, "%s | %s | %s\n", id, label, value)
}

func (p *page) pct(label string, d decimal.Decimal)    { p.fact(label, signed(d)+"%", false) }
func (p *page) points(label string, d decimal.Decimal) { p.fact(label, signed(d)+"%p", false) }
func (p *page) count(label string, n int, unit string) {
	p.fact(label, fmt.Sprintf("%d%s", n, unit), false)
}
func (p *page) won(label string, d decimal.Decimal) { p.fact(label, won(d), true) }

func (p *page) pctIf(label string, d *decimal.Decimal) {
	if d == nil {
		p.say(label + ": 모름")
		return
	}
	p.pct(label, *d)
}

// say adds a sentence of the server's own; its figures become facts.
func (p *page) say(s string) {
	p.b.WriteString(p.f.quote(p.source+"의 설명", p.source, p.asOf, s) + "\n")
}

// decided says why something is held back or estimated. False when there is nothing to show.
func (p *page) decided(d app.Decision) bool {
	switch d.State {
	case app.Withheld:
		p.say("보류: " + d.Reason)
		return false
	case app.Estimated:
		p.say("추정값: " + d.Reason)
	}
	return true
}

var classLabels = map[domain.AssetClass]string{
	domain.KREquity: "국내 주식", domain.KRListedGlobalETF: "국내 상장 해외 ETF", domain.KRWCash: "원화 현금",
	domain.USEquity: "미국 주식", domain.USETF: "미국 ETF", domain.USDCash: "달러 현금",
}

var assetLabels = map[domain.BacktestAsset]string{
	domain.USStock: "미국 주식", domain.ExUSStock: "미국 밖 선진국 주식", domain.USBond: "미국 국채 10년", domain.USBill: "미국 단기 국채",
}

var stateLabels = map[string]string{
	"registered": "적어 둠", "failed": "조건에 못 미침", "tested": "백테스트 통과", "paper": "모의 운용 중",
	"active": "쓰는 중", "former": "전에 씀", "dropped": "버림",
}

const maxHoldings = 30

var tools = []tool{
	{
		label: "계좌 구성",
		spec:  ToolSpec{Name: "get_portfolio", Description: "지금 계좌의 구성: 자산군과 종목별 비중, 수익률, 달러 노출, 레버리지, 한 자산에 몰린 정도. 계좌에 무엇이 얼마나 있는지, 왜 오르내렸는지 물을 때 부릅니다."},
		run: func(ctx context.Context, s Sources, account string, _ map[string]string, p *page) error {
			v, err := s.Portfolio.Latest(ctx, account)
			if err != nil {
				return err
			}
			p.at(v.AsOf)
			for _, n := range v.Quality.Notices {
				p.say("주의: " + n)
			}
			p.won("총자산", v.TotalKRW)
			p.won("평가손익", v.ProfitLossKRW)
			p.pct("산 값에 견준 평가수익률", v.ProfitLossRatePct)
			p.pctIf("최근 거래일의 손익률", v.DailyProfitLossRatePct)
			p.pct("현금을 뺀 투자 비중", v.MarketExposure.InvestedPct)
			p.pctIf("현금 비중", v.TotalCashPct)
			p.pctIf("레버리지를 곱한 투자 노출", v.MarketExposure.GrossPct)
			p.pct("달러에 따라 움직이는 비중", v.CurrencyExposure.USDEffectivePct)
			for _, c := range slices.Concat(v.TrackA.AssetClasses, v.TrackB.AssetClasses) {
				p.pctIf("자산군 비중: "+classLabels[c.AssetClass], c.PortfolioWeightPct)
			}
			for i, h := range v.Holdings {
				if i == maxHoldings {
					p.say(fmt.Sprintf("비중이 작은 종목 %d개는 줄였습니다", len(v.Holdings)-i))
					break
				}
				name := h.Name + " (" + classLabels[h.AssetClass] + ")"
				p.pct(name+" 비중", h.PortfolioWeightPct)
				p.pct(name+" 평가수익률", h.ProfitLossRatePct)
				if h.Leverage != nil && !h.Leverage.Equal(decimal.NewFromInt(1)) {
					p.fact(name+" 하루 움직임의 배수", signed(*h.Leverage)+"배", false)
				}
			}
			if v.Concentration.State != "checked" {
				p.say("한 자산에 몰리는 한도: 정하지 않았거나 판단을 보류함")
			}
			for _, b := range v.Concentration.Breaches {
				p.pct("한도를 넘은 "+b.Label+"의 노출", b.GrossPct)
				p.pct("그 한도", b.LimitPct)
			}
			return nil
		},
	},
	{
		label: "목표 비중",
		spec:  ToolSpec{Name: "get_targets", Description: "사용자가 정한 목표 비중과 지금 비중의 차이, 허용 폭. 목표에서 얼마나 벗어났는지, 다음에 무엇을 채울지 물을 때 부릅니다."},
		run: func(ctx context.Context, s Sources, account string, _ map[string]string, p *page) error {
			v, err := s.Targets.Get(ctx, account)
			if err != nil {
				return err
			}
			p.at(v.AsOf)
			if v.Targets == nil {
				p.say("목표 비중을 아직 정하지 않았습니다")
				return nil
			}
			p.points("허용 폭", v.Targets.BandPct)
			if !p.decided(v.Decision) {
				return nil
			}
			for _, l := range v.Lines {
				name := l.Label
				if l.ID == domain.TargetCash {
					name = "현금"
				}
				if !l.Targeted {
					name += " (목표에 없음)"
				}
				p.pct(name+" 목표", l.TargetPct)
				p.pct(name+" 지금", l.CurrentPct)
				p.points(name+" 차이", l.DriftPct)
				p.say(name + ": " + map[string]string{"within": "허용 폭 안", "over": "허용 폭보다 많음", "under": "허용 폭보다 적음"}[string(l.State)])
			}
			if v.Cap.Over {
				p.say("이 목표대로 채우면 투자 원칙의 위험자산 상한을 넘습니다")
			}
			return nil
		},
	},
	{
		label: "넣은 돈의 성과",
		spec:  ToolSpec{Name: "get_returns", Description: "처음 돈을 넣은 날부터 지금까지 넣은 돈이 거둔 수익률(비용과 세금, 배당 포함). 지금까지 얼마나 벌었는지 물을 때 부릅니다."},
		run: func(ctx context.Context, s Sources, account string, _ map[string]string, p *page) error {
			v, err := s.Returns.Since(ctx, account, "")
			if err != nil {
				return err
			}
			p.at(v.AsOf)
			if !p.decided(v.Decision) {
				return nil
			}
			p.say("처음 돈을 넣은 날: " + v.Since)
			p.count("지난 날", v.Days, "일")
			if v.NetPaidInKRW != nil && v.GainKRW != nil {
				p.won("넣은 돈에서 뺀 돈을 뺀 금액", *v.NetPaidInKRW)
				p.won("번 돈", *v.GainKRW)
			}
			if v.Return != nil {
				p.pct("기간 전체 수익률(넣은 때와 크기를 셈함)", v.Return.PeriodPct)
				if v.Return.YearlyPct != nil {
					p.pct("1년으로 바꾼 수익률", *v.Return.YearlyPct)
				} else {
					p.say("1년이 안 되어 연 수익률은 내지 않습니다")
				}
			}
			return nil
		},
	},
	{
		label: "낙폭과 흔들림",
		spec:  ToolSpec{Name: "get_risk", Description: "기록에서 가장 높았던 때보다 지금 얼마나 떨어져 있는지, 가장 크게 떨어진 폭과 변동성. 위험이나 하락을 물을 때 부릅니다."},
		run: func(ctx context.Context, s Sources, account string, _ map[string]string, p *page) error {
			v, err := s.Risk.Get(ctx, account)
			if err != nil {
				return err
			}
			if v.AsOf != nil {
				p.at(*v.AsOf)
			}
			p.count("기록한 날", v.Records, "일")
			if !p.decided(v.Decision) || v.Risk == nil {
				return nil
			}
			p.say("첫 기록: " + v.Since)
			p.pct("가장 높았던 때와 견준 지금", v.Risk.DrawdownPct)
			p.pct("기록에서 가장 크게 떨어진 폭", v.Risk.MaxDrawdownPct)
			if v.Risk.MaxPeakDate != "" {
				p.say("그 기간: " + v.Risk.MaxPeakDate + "부터 " + v.Risk.MaxTroughDate + "까지")
			}
			p.pctIf("1년으로 바꾼 변동성", v.Risk.VolatilityPct)
			return nil
		},
	},
	{
		label: "투자 원칙",
		spec:  ToolSpec{Name: "get_principles", Description: "사용자가 정한 투자 원칙: 위험자산 상한과 지금 위험자산 비중, 폭락 가정, 비상금, 적극적 투자의 최대 비중. 감당할 만한지, 원칙에 맞는지 물을 때 부릅니다."},
		run: func(ctx context.Context, s Sources, _ string, _ map[string]string, p *page) error {
			v, err := s.Principles.Get(ctx)
			if err != nil {
				return err
			}
			if v.Version == 0 {
				p.say("투자 원칙을 아직 정하지 않았습니다")
				return nil
			}
			p.at(*v.SavedAt)
			x := v.Principles
			p.pct("폭락 때 위험자산이 떨어진다고 가정한 폭", x.CrashPct)
			p.count("비상금으로 두는 생활비", x.EmergencyMonths, "개월치")
			p.pct("적극적 투자의 최대 비중", x.SatelliteMaxPct)
			p.pct("알림을 받는 낙폭", x.DrawdownAlert())
			if x.MaxLossKRW != nil {
				p.won("견딜 수 있다고 정한 손실", *x.MaxLossKRW)
			}
			p.count("전략을 바꿀지 정하는 주기", x.StrategyIntervalMonths, "개월")
			if !p.decided(v.Assessment.Decision) || v.Assessment.RiskCap == nil {
				return nil
			}
			c := v.Assessment.RiskCap
			p.pct("위험자산 상한", c.CapPct)
			p.pct("지금 위험자산 비중", c.RiskyPct)
			p.pct("꼭 필요한 돈을 뺀 나머지의 비중", c.CapacityPct)
			p.pctIf("견딜 손실로 본 상한", c.TolerancePct)
			p.won("상한까지 채웠을 때 폭락의 손실", c.CrashLossKRW)
			if c.Over {
				p.say("지금 위험자산이 상한을 넘었습니다")
			}
			return nil
		},
	},
	{
		label: "알림",
		spec:  ToolSpec{Name: "get_alerts", Description: "PBai가 알린 일 가운데 아직 끝나지 않은 것. 지금 신경 쓸 일이 있는지 물을 때 부릅니다."},
		run: func(ctx context.Context, s Sources, account string, _ map[string]string, p *page) error {
			v, err := s.Alerts.List(ctx)
			if err != nil {
				return err
			}
			none := true
			for _, a := range v.Alerts {
				if a.ClosedAt != nil || a.AccountID != "" && a.AccountID != account {
					continue
				}
				none = false
				p.at(a.OpenedAt)
				p.say(p.asOf + "에 알림: " + a.Message)
			}
			if none {
				p.say("끝나지 않은 알림이 없습니다")
			}
			return nil
		},
	},
	{
		label: "전략과 백테스트",
		spec:  ToolSpec{Name: "get_strategies", Description: "등록한 전략의 상태와 검증 결과, 모의 운용, 지금까지 백테스트한 횟수. 전략이나 백테스트를 물을 때 부릅니다."},
		run: func(ctx context.Context, s Sources, _ string, _ map[string]string, p *page) error {
			tried, err := s.Backtests.List(ctx)
			if err != nil {
				return err
			}
			p.count("서로 다른 조건으로 돌린 백테스트", tried.Tries, "가지")
			v, err := s.Strategies.List(ctx)
			if err != nil {
				return err
			}
			if len(v.Items) == 0 {
				p.say("등록한 전략이 없습니다")
			}
			for i, x := range v.Items {
				if i == 5 {
					p.say("더 오래된 전략은 줄였습니다")
					break
				}
				name := "전략 '" + p.f.quote("전략 이름", p.source, "", x.Card.Name) + "'"
				p.b.WriteString(name + ": " + stateLabels[x.State] + "\n")
				short := fmt.Sprintf("전략 %d", i+1)
				p.b.WriteString("아래에서 " + short + "로 부름\n")
				for _, w := range x.Card.Spec.Weights {
					p.pct(short+"의 "+assetLabels[w.Asset]+" 비중", w.Pct)
				}
				if x.Card.Spec.TrendMonths > 0 {
					p.count(short+"의 추세 평균 기간", x.Card.Spec.TrendMonths, "개월")
				}
				if t := x.Test; t != nil {
					if t.Mock {
						p.say(short + "의 검증은 지어낸 자료로 했습니다")
					}
					p.pct(short+" 백테스트 연 수익률(세금 뒤)", t.Strategy.CAGRPct)
					p.pct(short+" 백테스트 최대 낙폭", t.Strategy.MaxDrawdownPct)
					if t.LeftAlone != nil {
						p.pct("같은 비중을 그대로 둔 연 수익률", t.LeftAlone.CAGRPct)
						p.pct("같은 비중을 그대로 둔 최대 낙폭", t.LeftAlone.MaxDrawdownPct)
					}
					p.pctIf(short+"가 정말 더 나을 확률(시도 횟수를 셈함)", t.ConfidencePct)
					for _, why := range t.Failures {
						p.say(short + " 탈락 이유: " + why)
					}
				}
				if m := x.Paper; m != nil {
					p.say(short + " 모의 운용: " + m.From + "부터 " + m.To + "까지")
					p.pct(short+" 모의 운용의 변화", m.ChangePct)
				}
			}
			return nil
		},
	},
	{
		label: "배우기",
		spec: ToolSpec{Name: "get_lesson", Description: "배우기 주제의 검증된 설명과 사용자가 그것을 얼마나 익혔는지. 투자 개념을 설명하기 전에 맞는 주제가 있으면 부릅니다. " +
			"drawdown: 낙폭과 회복, loss: 비중과 손실, currency: 환율, leverage: 레버리지 상품, cost: 비용, tries: 여러 번 시험한 백테스트, timing: 나눠 넣은 돈의 수익률.",
			Args: map[string][]string{"topic": app.LessonIDs()}},
		run: func(ctx context.Context, s Sources, _ string, args map[string]string, p *page) error {
			title, text, err := s.Learning.Explanation(args["topic"])
			if err != nil {
				return err
			}
			p.source = "배우기: " + title
			p.say(text)
			v, err := s.Learning.List(ctx)
			if err != nil {
				return err
			}
			for _, x := range v.Topics {
				if x.ID == args["topic"] {
					p.say("사용자: " + map[string]string{"new": "처음 보는 주제. 풀린 예부터 차근차근 설명합니다", "learning": "배우는 중", "known": "익힌 주제. 짧게 설명합니다"}[x.State])
				}
			}
			return nil
		},
	},
}

func specs() []ToolSpec {
	out := make([]ToolSpec, len(tools))
	for i, t := range tools {
		out[i] = t.spec
	}
	return out
}

// use runs the tool a call names. The account is the run's, never the model's.
func use(ctx context.Context, s Sources, accountID string, c Call, f *facts) (label, text string, failed bool) {
	for _, t := range tools {
		if t.spec.Name != c.Name {
			continue
		}
		for name, values := range t.spec.Args {
			if !slices.Contains(values, c.Args[name]) {
				return t.label, fmt.Sprintf("%s는 다음 가운데 하나여야 합니다: %s", name, strings.Join(values, ", ")), true
			}
		}
		p := &page{f: f, source: t.label}
		switch err := t.run(ctx, s, accountID, c.Args, p); {
		case errors.Is(err, app.ErrNotFound):
			return t.label, "아직 기록이 없습니다", false
		case err != nil: // its text may hold what the provider sent
			return t.label, "지금은 읽을 수 없습니다", true
		}
		return t.label, p.b.String(), false
	}
	return c.Name, "없는 도구입니다", true
}
