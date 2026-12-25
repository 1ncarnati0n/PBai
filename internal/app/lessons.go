package app

import (
	"fmt"
	"math"
	"strconv"
	"strings"
)

// lesson is one idea with a question the server can make up, work out and mark
// by itself. No model takes part: a tutor that is wrong about the arithmetic
// teaches the wrong thing.
type lesson struct {
	id, title, why string
	text           string // paragraphs
	// examples are made-up figures, used in turn when the account has none that fit.
	examples [][]float64
	// make builds the question from the figures; false when they do not make a fair one.
	make func(x []float64) (question, bool)
}

type question struct {
	prompt  string
	choices []float64 // percentages; the first is right until sorted
	working string
}

var lessons = []lesson{
	{
		id: "drawdown", title: "떨어진 뒤 본전까지", why: "크게 떨어지지 않는 것이 왜 중요한지 압니다",
		text: "떨어진 비율과 본전까지 올라야 하는 비율은 다릅니다. 떨어지면 다시 불어날 바탕이 작아지기 때문입니다.\n\n" +
			"100이 20% 떨어지면 80입니다. 80이 100이 되려면 20이 늘어야 하고, 20은 80의 25%입니다. 50% 떨어지면 두 배가 되어야 하니 100% 올라야 합니다.\n\n" +
			"낙폭이 클수록 차이가 빠르게 벌어집니다. 그래서 수익률이 조금 낮더라도 낙폭을 줄이는 쪽이 나을 때가 있습니다.",
		examples: [][]float64{{20}, {40}, {30}, {10}},
		make: func(x []float64) (question, bool) {
			d := x[0]
			return question{
				prompt:  fmt.Sprintf("계좌가 가장 높았던 때보다 %s 떨어졌습니다. 그 높이로 돌아가려면 몇 %% 올라야 할까요?", percent(d)),
				choices: []float64{d / (100 - d) * 100, d, 2 * d, d / (100 + d) * 100},
				working: fmt.Sprintf("남은 것은 %s입니다. %s ÷ %s = %s", percent(100-d), percent(d), percent(100-d), percent(d/(100-d)*100)),
			}, d >= 5 && d <= 80
		},
	},
	{
		id: "loss", title: "투자한 몫과 계좌의 손실", why: "폭락 때 계좌가 얼마나 줄지 미리 가늠합니다",
		text: "계좌 전체의 손실은 두 가지를 곱한 값입니다. 투자한 몫이 총자산에서 차지하는 비중과, 그 투자한 자산이 떨어진 비율입니다.\n\n" +
			"총자산의 70%를 투자했고 그것이 40% 떨어지면 계좌는 28% 줄어듭니다. 나머지 30%는 현금이라 그대로입니다.\n\n" +
			"무엇이 언제 떨어질지는 고를 수 없지만 비중은 고를 수 있습니다. 투자 원칙의 위험자산 상한이 바로 이 곱셈을 거꾸로 푼 것입니다.",
		examples: [][]float64{{60, 45}, {80, 30}, {55, 40}},
		make: func(x []float64) (question, bool) {
			w, c := x[0], x[1]
			return question{
				prompt:  fmt.Sprintf("총자산의 %s를 투자했고 나머지는 현금입니다. 투자한 자산이 모두 %s 떨어지면 총자산은 몇 %% 줄어들까요?", percent(w), percent(c)),
				choices: []float64{w * c / 100, c, w, (100 - w) * c / 100},
				working: fmt.Sprintf("%s × %s = %s", percent(w), percent(c), percent(w*c/100)),
			}, w > 0 && w <= 100 && c > 0 && c <= 100
		},
	},
	{
		id: "currency", title: "환율이 계좌에 주는 영향", why: "달러 자산의 비중이 무엇을 뜻하는지 압니다",
		text: "원화로 재는 계좌에서 달러에 따라 움직이는 자산은 값이 그대로여도 환율이 바뀌면 평가액이 바뀝니다. 환헤지를 하지 않은 국내 상장 해외 ETF도 원화로 사고팔 뿐 달러에 따라 움직입니다.\n\n" +
			"총자산의 40%가 달러에 따라 움직일 때 환율만 10% 내리면 계좌는 4% 줄어듭니다.\n\n" +
			"환율은 손실도 이익도 줄 수 있습니다. 방향을 맞히려 하기보다 비중이 견딜 만한지 봅니다.",
		examples: [][]float64{{40}, {25}, {70}},
		make: func(x []float64) (question, bool) {
			s := x[0]
			return question{
				prompt:  fmt.Sprintf("총자산의 %s가 달러에 따라 움직입니다. 다른 값은 그대로이고 원/달러 환율만 10%% 내리면, 원화로 잰 총자산은 어떻게 될까요?", percent(s)),
				choices: []float64{-s / 10, -10, 0, s / 10},
				working: fmt.Sprintf("%s × 10%% = %s만큼 줄어듭니다", percent(s), percent(s/10)),
			}, s >= 5 && s <= 95
		},
	},
	{
		id: "leverage", title: "두 배 상품을 이틀 들고 있으면", why: "레버리지 상품이 왜 두 배로 벌어 주지 않는지 압니다",
		text: "레버리지 상품은 하루의 움직임을 몇 배로 따라갑니다. 다음 날에는 바뀐 값에서 다시 시작하므로, 여러 날이 지나면 기초지수의 몇 배와 달라집니다.\n\n" +
			"지수가 10% 오르고 10% 내리면 100 → 110 → 99로 1% 손실입니다. 두 배 상품은 20% 오르고 20% 내려 100 → 120 → 96으로 4% 손실입니다. 두 배인 2%가 아닙니다.\n\n" +
			"오르내림이 심할수록 이 차이가 커집니다.",
		examples: [][]float64{{20}, {30}, {5}, {15}},
		make: func(x []float64) (question, bool) {
			r := x[0]
			return question{
				prompt:  fmt.Sprintf("지수가 하루에 %s 오르고 다음 날 %s 내렸습니다. 하루 움직임의 두 배를 따라가는 상품은 이틀 뒤 어떻게 될까요?", percent(r), percent(r)),
				choices: []float64{-4 * r * r / 100, 0, -r * r / 100, -2 * r * r / 100},
				working: fmt.Sprintf("%s 오른 뒤 %s 내립니다. (1 + %g) × (1 − %g) − 1 = %s", percent(2*r), percent(2*r), 2*r/100, 2*r/100, percent(-4*r*r/100)),
			}, r >= 5 && r <= 40
		},
	},
	{
		id: "cost", title: "해마다 내는 비용", why: "작은 비용이 오래 쌓이면 얼마나 되는지 압니다",
		text: "비용은 해마다 빠지고, 빠진 만큼 다시 불어날 기회도 사라집니다. 그래서 오래 둘수록 차이가 벌어집니다.\n\n" +
			"비용 없이 해마다 6% 불어난다면 30년 뒤에는 5.74배입니다. 해마다 1%포인트를 비용으로 내면 4.32배로, 25% 적습니다.\n\n" +
			"미래의 수익률은 알 수 없지만 비용은 미리 압니다. 고를 수 있는 것부터 줄입니다.",
		examples: [][]float64{{5, 1, 20}, {6, 2, 20}, {7, 1, 30}},
		make: func(x []float64) (question, bool) {
			g, f, y := x[0], x[1], x[2]
			less := (1 - math.Pow((100+g-f)/(100+g), y)) * 100
			return question{
				prompt:  fmt.Sprintf("비용이 없으면 해마다 %s 불어납니다. 비용으로 해마다 %s포인트를 내면 %g년 뒤 쌓인 돈은 비용이 없을 때보다 몇 %% 적을까요?", percent(g), percent(f), y),
				choices: []float64{less, f, f * y, g + f},
				working: fmt.Sprintf("1 − (%g ÷ %g)의 %g제곱 = %s", 1+(g-f)/100, 1+g/100, y, percent(less)),
			}, g > f && f > 0 && y >= 5
		},
	},
	{
		id: "tries", title: "여러 번 시험한 전략", why: "백테스트가 좋아 보일 때 무엇을 의심할지 압니다",
		text: "아무 효과가 없는 전략도 우연히 좋아 보일 때가 있습니다. 하나만 시험하면 드물지만, 여러 개를 시험하고 가장 좋은 것을 고르면 우연을 고를 확률이 커집니다.\n\n" +
			"우연히 좋아 보일 확률이 하나에 5%라면, 5개 가운데 적어도 하나가 좋아 보일 확률은 23%입니다. 다섯 개가 서로 상관없다고 보고 셈한 값입니다.\n\n" +
			"그래서 PBai는 시험한 횟수를 모두 남기고, 전략을 등록할 때 그 수를 함께 보여 줍니다.",
		examples: [][]float64{{10}, {15}, {8}},
		make: func(x []float64) (question, bool) {
			n := x[0]
			p := (1 - math.Pow(0.95, n)) * 100
			return question{
				prompt:  fmt.Sprintf("아무 효과가 없는 전략 %g개를 시험합니다. 하나가 우연히 좋아 보일 확률은 5%%이고 서로 상관이 없습니다. 적어도 하나가 좋아 보일 확률은 얼마일까요?", n),
				choices: []float64{p, 5, 5 * n, 5 / n},
				working: fmt.Sprintf("모두 좋아 보이지 않을 확률은 0.95의 %g제곱입니다. 1 − 그 값 = %s", n, percent(p)),
			}, n >= 4 && n <= 19 && n == math.Trunc(n)
		},
	},
	{
		id: "timing", title: "나눠 넣은 돈의 수익률", why: "투자 수익률과 내 돈의 수익률이 왜 다른지 압니다",
		text: "돈을 여러 번 나눠 넣으면 상품이 거둔 수익률과 내 돈이 거둔 수익률이 달라집니다. 많이 넣은 뒤에 떨어지면 내 손실이 더 큽니다.\n\n" +
			"100을 넣어 20% 오르면 120입니다. 여기에 100을 더 넣어 220이 된 뒤 20% 내리면 176입니다. 상품은 두 기간에 4% 손실이지만, 넣은 돈 200에 견주면 12% 손실입니다.\n\n" +
			"PBai의 성과 화면은 넣은 때와 크기를 함께 셈한 내 돈의 수익률을 보여 줍니다.",
		examples: [][]float64{{10}, {30}, {15}},
		make: func(x []float64) (question, bool) {
			r := x[0]
			mine := (((100+r)+100)*(100-r)/100/200 - 1) * 100
			return question{
				prompt:  fmt.Sprintf("100을 넣어 %s 올랐습니다. 그때 100을 더 넣었고, 그 뒤 %s 내렸습니다. 넣은 돈 200에 견주면 지금 몇 %%일까요?", percent(r), percent(r)),
				choices: []float64{mine, 0, -r * r / 100, -r},
				working: fmt.Sprintf("(%g + 100) × %g = %g, 이것을 200과 견주면 %s", 100+r, 1-r/100, round1((200+r)*(100-r)/100), percent(mine)),
			}, r >= 5 && r <= 50
		},
	},
}

func round1(x float64) float64 { return math.Round(x*10) / 10 }

func percent(x float64) string {
	x = round1(x)
	if x == 0 {
		x = 0 // not -0
	}
	return strings.Replace(strconv.FormatFloat(x, 'f', -1, 64), "-", "−", 1) + "%"
}
