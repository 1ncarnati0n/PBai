package indicator

import (
	"fmt"
	"math"
	"slices"
	"strconv"
	"strings"

	"github.com/shopspring/decimal"
)

// Series is the finished bars of one security, oldest first, all of one length.
type Series struct {
	High, Low, Close, Volume []float64
}

// Definition describes one indicator well enough to offer it, draw it and
// explain it without knowing it by name.
type Definition struct {
	ID      string      `json:"id"`
	Name    string      `json:"name"`
	Short   string      `json:"short" doc:"Name for a chart legend"`
	Group   string      `json:"group" enum:"trend,band,momentum,volatility,volume"`
	Pane    string      `json:"pane" enum:"price,volume,own" doc:"Drawn over the prices, over the volume, or in a pane of its own"`
	Summary string      `json:"summary" doc:"What it shows and how it is calculated here"`
	Params  []Parameter `json:"params"`
	Lines   []LineDef   `json:"lines"`
	Levels  []float64   `json:"levels" doc:"Customary reference levels, not advice"`
	Fill    []string    `json:"fill" doc:"Two line ids whose gap is shaded, or empty"`
	calc    func(s Series, p []float64) [][]float64
	offsets func(p []float64) []int
}

type Parameter struct {
	Label   string  `json:"label"`
	Default float64 `json:"default"`
	Min     float64 `json:"min"`
	Max     float64 `json:"max"`
	Step    float64 `json:"step" doc:"1 for whole numbers"`
}

type LineDef struct {
	ID    string `json:"id"`
	Label string `json:"label"`
	Kind  string `json:"kind" enum:"line,histogram,dots"`
}

// Request is one indicator with its parameters settled.
type Request struct {
	Def    Definition
	Params []float64
}

// MaxRequests bounds one chart.
const MaxRequests = 16

const maxWindow = 400

func n(label string, def float64) Parameter {
	return Parameter{Label: label, Default: def, Min: 1, Max: maxWindow, Step: 1}
}
func atLeast2(label string, def float64) Parameter {
	p := n(label, def)
	p.Min = 2
	return p
}
func factor(label string, def, min, max, step float64) Parameter {
	return Parameter{Label: label, Default: def, Min: min, Max: max, Step: step}
}
func line(id, label string) LineDef { return LineDef{ID: id, Label: label, Kind: "line"} }

func single(label string) []LineDef { return []LineDef{line("value", label)} }

func one(f func(s Series, n int) []float64) func(Series, []float64) [][]float64 {
	return func(s Series, p []float64) [][]float64 { return [][]float64{f(s, int(p[0]))} }
}

var bands = []LineDef{line("upper", "상단"), line("middle", "중심"), line("lower", "하단")}
var upperLower = []string{"upper", "lower"}

var catalog = []Definition{
	{ID: "sma", Name: "단순이동평균", Short: "MA", Group: "trend", Pane: "price",
		Summary: "최근 n봉 종가의 평균입니다.",
		Params:  []Parameter{n("기간", 20)}, Lines: single("평균"),
		calc: one(func(s Series, n int) []float64 { return sma(s.Close, n) })},
	{ID: "ema", Name: "지수이동평균", Short: "EMA", Group: "trend", Pane: "price",
		Summary: "최근 봉에 더 큰 무게를 둔 평균입니다. 첫 값은 처음 n봉의 단순평균입니다.",
		Params:  []Parameter{n("기간", 20)}, Lines: single("평균"),
		calc: one(func(s Series, n int) []float64 { return ema(s.Close, n) })},
	{ID: "wma", Name: "가중이동평균", Short: "WMA", Group: "trend", Pane: "price",
		Summary: "가장 오래된 봉 1에서 최근 봉 n까지 무게를 고르게 늘린 평균입니다.",
		Params:  []Parameter{n("기간", 20)}, Lines: single("평균"),
		calc: one(func(s Series, n int) []float64 { return wma(s.Close, n) })},
	{ID: "vwma", Name: "거래량가중 이동평균", Short: "VWMA", Group: "trend", Pane: "price",
		Summary: "거래량이 많은 봉에 더 큰 무게를 둔 평균입니다. 하루 안의 체결로 내는 VWAP과는 다릅니다.",
		Params:  []Parameter{n("기간", 20)}, Lines: single("평균"),
		calc: one(vwma)},
	{ID: "ichimoku", Name: "일목균형표", Short: "일목", Group: "trend", Pane: "price",
		Summary: "기간마다 최고가와 최저가의 가운데를 이은 선입니다. 선행스팬은 앞으로, 후행스팬은 뒤로 기준 기간만큼(당일 포함) 옮겨 그립니다. 앞쪽 날짜는 평일만 센 것이라 휴장일은 빠지지 않습니다.",
		Params:  []Parameter{atLeast2("전환", 9), atLeast2("기준", 26), atLeast2("선행2", 52)},
		Lines:   []LineDef{line("conversion", "전환선"), line("base", "기준선"), line("spanA", "선행스팬1"), line("spanB", "선행스팬2"), line("lagging", "후행스팬")},
		Fill:    []string{"spanA", "spanB"}, calc: ichimoku,
		offsets: func(p []float64) []int { d := int(p[1]) - 1; return []int{0, 0, d, d, -d} }},
	{ID: "psar", Name: "파라볼릭 SAR", Short: "SAR", Group: "trend", Pane: "price",
		Summary: "추세를 따라가며 좁혀지는 점입니다. 가격이 점을 지나면 반대쪽으로 옮겨 갑니다.",
		Params:  []Parameter{factor("가속", 0.02, 0.01, 0.2, 0.01), factor("최대", 0.2, 0.05, 1, 0.05)},
		Lines:   []LineDef{{ID: "value", Label: "SAR", Kind: "dots"}}, calc: psar},
	{ID: "supertrend", Name: "슈퍼트렌드", Short: "ST", Group: "trend", Pane: "price",
		Summary: "고가와 저가의 가운데에서 ATR의 배수만큼 떨어진 선입니다. 상승 구간은 가격 아래, 하락 구간은 가격 위에 그립니다.",
		Params:  []Parameter{n("ATR 기간", 10), factor("배수", 3, 0.5, 10, 0.5)},
		Lines:   []LineDef{line("up", "상승"), line("down", "하락")}, calc: supertrend},

	{ID: "bb", Name: "볼린저밴드", Short: "BB", Group: "band", Pane: "price",
		Summary: "단순이동평균에서 표준편차(모집단 기준)의 배수만큼 위아래로 벌린 띠입니다.",
		Params:  []Parameter{atLeast2("기간", 20), factor("배수", 2, 0.5, 5, 0.5)}, Lines: bands, Fill: upperLower, calc: bollinger},
	{ID: "envelope", Name: "엔벨로프", Short: "ENV", Group: "band", Pane: "price",
		Summary: "단순이동평균에서 일정한 비율만큼 위아래로 벌린 띠입니다.",
		Params:  []Parameter{n("기간", 20), factor("비율(%)", 5, 0.5, 50, 0.5)}, Lines: bands, Fill: upperLower, calc: envelope},
	{ID: "keltner", Name: "켈트너 채널", Short: "KC", Group: "band", Pane: "price",
		Summary: "지수이동평균에서 ATR의 배수만큼 위아래로 벌린 띠입니다.",
		Params:  []Parameter{n("기간", 20), n("ATR 기간", 10), factor("배수", 2, 0.5, 10, 0.5)}, Lines: bands, Fill: upperLower, calc: keltner},
	{ID: "donchian", Name: "돈치안 채널", Short: "DC", Group: "band", Pane: "price",
		Summary: "최근 n봉(당일 포함)의 최고가와 최저가, 그리고 그 가운데입니다.",
		Params:  []Parameter{n("기간", 20)}, Lines: bands, Fill: upperLower, calc: donchian},

	{ID: "rsi", Name: "RSI", Short: "RSI", Group: "momentum", Pane: "own",
		Summary: "오른 폭의 평균이 전체 움직임에서 차지하는 비율(0~100)입니다. 와일더 평활을 씁니다. 자료가 시작된 뒤 종가가 한 번도 움직이지 않았으면 정할 수 없어 비워 둡니다.",
		Params:  []Parameter{n("기간", 14)}, Lines: single("RSI"), Levels: []float64{30, 70},
		calc: one(func(s Series, n int) []float64 { return rsi(s.Close, n) })},
	{ID: "macd", Name: "MACD", Short: "MACD", Group: "momentum", Pane: "own",
		Summary: "짧은 지수이동평균에서 긴 지수이동평균을 뺀 값과, 그 값의 지수이동평균(신호선)입니다. 막대는 둘의 차이입니다.",
		Params:  []Parameter{n("단기", 12), n("장기", 26), n("신호", 9)},
		Lines:   []LineDef{{ID: "histogram", Label: "차이", Kind: "histogram"}, line("macd", "MACD"), line("signal", "신호")}, Levels: []float64{0}, calc: macd},
	{ID: "stoch", Name: "스토캐스틱(슬로우)", Short: "Stoch", Group: "momentum", Pane: "own",
		Summary: "최근 n봉의 최저가와 최고가 사이에서 종가가 있는 자리(0~100)입니다. %K는 그 값의 평균, %D는 %K의 평균입니다.",
		Params:  []Parameter{n("기간", 14), n("%K 평활", 3), n("%D", 3)},
		Lines:   []LineDef{line("k", "%K"), line("d", "%D")}, Levels: []float64{20, 80}, calc: stochastic},
	{ID: "cci", Name: "CCI", Short: "CCI", Group: "momentum", Pane: "own",
		Summary: "대표가격(고가 · 저가 · 종가의 평균)이 자기 평균에서 평소보다 얼마나 떨어졌는지 봅니다.",
		Params:  []Parameter{atLeast2("기간", 20)}, Lines: single("CCI"), Levels: []float64{-100, 100}, calc: one(cci)},
	{ID: "willr", Name: "윌리엄스 %R", Short: "%R", Group: "momentum", Pane: "own",
		Summary: "최근 n봉의 최고가에서 종가가 내려온 정도(-100~0)입니다.",
		Params:  []Parameter{n("기간", 14)}, Lines: single("%R"), Levels: []float64{-80, -20}, calc: one(williams)},
	{ID: "roc", Name: "변화율(ROC)", Short: "ROC", Group: "momentum", Pane: "own",
		Summary: "n봉 전 종가와 견준 변화율(%)입니다.",
		Params:  []Parameter{n("기간", 12)}, Lines: single("ROC"), Levels: []float64{0},
		calc: one(func(s Series, n int) []float64 { return roc(s.Close, n) })},
	{ID: "disparity", Name: "이격도", Short: "이격", Group: "momentum", Pane: "own",
		Summary: "종가를 단순이동평균으로 나눈 비율(%)입니다. 100이면 평균과 같습니다.",
		Params:  []Parameter{n("기간", 20)}, Lines: single("이격도"), Levels: []float64{100},
		calc: one(func(s Series, n int) []float64 { return ratio(s.Close, sma(s.Close, n), 100) })},
	{ID: "adx", Name: "ADX · DMI", Short: "ADX", Group: "momentum", Pane: "own",
		Summary: "+DI와 -DI는 오르는 힘과 내리는 힘, ADX는 방향과 상관없는 추세의 세기(0~100)입니다. 와일더 평활을 씁니다.",
		Params:  []Parameter{n("기간", 14)},
		Lines:   []LineDef{line("adx", "ADX"), line("plus", "+DI"), line("minus", "-DI")}, Levels: []float64{25}, calc: adx},

	{ID: "atr", Name: "ATR", Short: "ATR", Group: "volatility", Pane: "own",
		Summary: "하루에 움직인 폭(전날 종가에서 벌어진 폭 포함)의 와일더 평균입니다. 단위는 가격과 같습니다.",
		Params:  []Parameter{n("기간", 14)}, Lines: single("ATR"), calc: one(atr)},
	{ID: "hv", Name: "역사적 변동성", Short: "HV", Group: "volatility", Pane: "own",
		Summary: "종가 로그수익률의 표준편차(표본 기준)를 1년으로 환산한 값(%)입니다. 일봉 252, 주봉 52, 월봉 12를 1년으로 봅니다.",
		Params:  []Parameter{atLeast2("기간", 20)}, Lines: single("연 변동성")}, // needs perYear, see Compute,
	{ID: "bbw", Name: "볼린저밴드 폭", Short: "BBW", Group: "volatility", Pane: "own",
		Summary: "볼린저밴드의 위아래 폭을 중심선으로 나눈 비율(%)입니다.",
		Params:  []Parameter{atLeast2("기간", 20), factor("배수", 2, 0.5, 5, 0.5)}, Lines: single("폭"), calc: bandWidth},
	{ID: "bbp", Name: "볼린저밴드 %B", Short: "%B", Group: "volatility", Pane: "own",
		Summary: "종가가 볼린저밴드 안에서 있는 자리입니다. 0은 하단, 1은 상단입니다.",
		Params:  []Parameter{atLeast2("기간", 20), factor("배수", 2, 0.5, 5, 0.5)}, Lines: single("%B"), Levels: []float64{0, 1}, calc: percentB},
	{ID: "drawdown", Name: "낙폭", Short: "낙폭", Group: "volatility", Pane: "own",
		Summary: "받아 둔 자료 안의 이전 최고 종가에서 내려온 비율(%)입니다. 자료가 시작되기 전의 고점은 알지 못합니다.",
		Params:  []Parameter{}, Lines: single("낙폭"), Levels: []float64{0},
		calc: func(s Series, _ []float64) [][]float64 { return [][]float64{drawdown(s.Close)} }},

	{ID: "volsma", Name: "거래량 이동평균", Short: "거래량 MA", Group: "volume", Pane: "volume",
		Summary: "최근 n봉 거래량의 평균입니다.",
		Params:  []Parameter{n("기간", 20)}, Lines: single("평균"),
		calc: one(func(s Series, n int) []float64 { return sma(s.Volume, n) })},
	{ID: "obv", Name: "OBV", Short: "OBV", Group: "volume", Pane: "own",
		Summary: "오른 날의 거래량은 더하고 내린 날의 거래량은 뺀 누적값입니다. 자료의 첫날을 0으로 두므로 크기보다 방향을 봅니다.",
		Params:  []Parameter{}, Lines: single("OBV"),
		calc: func(s Series, _ []float64) [][]float64 { return [][]float64{obv(s)} }},
	{ID: "mfi", Name: "MFI", Short: "MFI", Group: "volume", Pane: "own",
		Summary: "거래대금을 무게로 쓴 RSI(0~100)입니다. 대표가격이 오른 날과 내린 날의 거래대금을 견줍니다.",
		Params:  []Parameter{n("기간", 14)}, Lines: single("MFI"), Levels: []float64{20, 80}, calc: one(mfi)},
}

// Catalog lists every indicator, in the order to offer them.
func Catalog() []Definition {
	out := slices.Clone(catalog)
	for i := range out { // JSON arrays, never null
		if out[i].Levels == nil {
			out[i].Levels = []float64{}
		}
		if out[i].Fill == nil {
			out[i].Fill = []string{}
		}
	}
	return out
}

// Parse reads "bb:20:2". Parameters left out take their defaults.
func Parse(text string) (Request, error) {
	parts := strings.Split(text, ":")
	i := slices.IndexFunc(catalog, func(d Definition) bool { return d.ID == parts[0] })
	if i < 0 {
		return Request{}, fmt.Errorf("모르는 지표입니다: %q", parts[0])
	}
	r := Request{Def: catalog[i]}
	if len(parts)-1 > len(r.Def.Params) {
		return Request{}, fmt.Errorf("%s: 값이 너무 많습니다", r.Def.Name)
	}
	for j, p := range r.Def.Params {
		v := p.Default
		if j+1 < len(parts) {
			var err error
			if v, err = strconv.ParseFloat(parts[j+1], 64); err != nil || !(v >= p.Min && v <= p.Max) || (p.Step == 1 && v != math.Trunc(v)) {
				kind := "수"
				if p.Step == 1 {
					kind = "정수"
				}
				return Request{}, fmt.Errorf("%s의 %s: %s부터 %s까지의 %s를 넣으세요", r.Def.Name, p.Label, format(p.Min), format(p.Max), kind)
			}
		}
		r.Params = append(r.Params, v)
	}
	if r.Def.ID == "macd" && r.Params[0] >= r.Params[1] {
		return Request{}, fmt.Errorf("MACD: 단기가 장기보다 짧아야 합니다")
	}
	return r, nil
}

func format(v float64) string { return strconv.FormatFloat(v, 'f', -1, 64) }

// Key is the canonical text of the request, every parameter written out.
func (r Request) Key() string {
	out := r.Def.ID
	for _, p := range r.Params {
		out += ":" + format(p)
	}
	return out
}

// Line is one computed line. Values align with the input; nil is unknown
// (warm-up or undefined), never zero. It is drawn Offset bars later.
type Line struct {
	Values []*decimal.Decimal
	Offset int
}

// Compute returns one line per LineDef. perYear is how many bars make a year.
func (r Request) Compute(s Series, perYear int) []Line {
	var raw [][]float64
	if r.Def.ID == "hv" {
		raw = [][]float64{volatility(s.Close, int(r.Params[0]), perYear)}
	} else {
		raw = r.Def.calc(s, r.Params)
	}
	out := make([]Line, len(raw))
	for i, values := range raw {
		out[i].Values = make([]*decimal.Decimal, len(values))
		if r.Def.offsets != nil {
			out[i].Offset = r.Def.offsets(r.Params)[i]
		}
		for j, v := range values {
			if math.IsNaN(v) || math.IsInf(v, 0) {
				continue
			}
			d := decimal.NewFromFloat(v).Round(4)
			out[i].Values[j] = &d
		}
	}
	return out
}
