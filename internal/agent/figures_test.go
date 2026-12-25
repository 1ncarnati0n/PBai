package agent

import (
	"strings"
	"testing"
)

func show(answer []Segment) string {
	var b strings.Builder
	for _, s := range answer {
		switch s.Kind {
		case "text":
			b.WriteString(s.Text)
		case "removed":
			b.WriteString("<빠짐>")
		default:
			b.WriteString("<" + s.Kind + " " + s.Text + ">")
		}
	}
	return b.String()
}

func TestCheckRemovesFiguresWithoutEvidence(t *testing.T) {
	f := newFacts()
	f.add(Fact{Label: "현금 비중", Value: "12.5%"})
	f.add(Fact{Label: "총자산", Value: "1,234,567원", Amount: true})
	f.allow("20% 떨어지면 KODEX 200선물2배는?")
	for in, want := range map[string]string{
		"현금은 [[F1]]이고 총자산은 [[F2]]입니다.":     "현금은 <fact 12.5%>이고 총자산은 <fact 1,234,567원>입니다.",
		"[[F1]]% · [[ F2 ]]원":              "<fact 12.5%> · <fact 1,234,567원>",
		"총자산은 1,234,567원입니다":               "총자산은 <빠짐>입니다",
		"약 123만 4,567원, 1억 2천만 원, ₩5000":   "약 <빠짐>, <빠짐>, <빠짐>",
		"$1,200 또는 300달러, 50 USD":          "<빠짐> 또는 <빠짐>, <빠짐>",
		"삼천만 원쯤, 약 십만원, 수백만 원, 몇만 원":       "<빠짐>쯤, 약 <빠짐>, 수<빠짐>, 몇<빠짐>",
		"１２３만원과 12345":                     "<빠짐>과 <빠짐>",
		"13%와 −5 퍼센트, 2.5배, 3%p, 십 퍼센트":    "<빠짐>와 <빠짐>, <빠짐>, <빠짐>, <빠짐>",
		"20% 떨어지면, 20 퍼센트":                 "20% 떨어지면, 20 퍼센트",
		"[[예:10%]] 떨어진다면 [[F9]] [[x]]":     "<example 10%> 떨어진다면 <빠짐> <빠짐>",
		"하지만 원칙은 두고, 만일 원하면 이 일이 원래대로":     "하지만 원칙은 두고, 만일 원하면 이 일이 원래대로",
		"2 백테스트, 3 조건, 2 엔비디아, 4 배당":       "2 백테스트, 3 조건, 2 엔비디아, 4 배당",
		"98,765 백테스트":                      "<빠짐>테스트",
		"2026-12-24에 3개월, S&P 500, 12월 5일": "2026-12-24에 3개월, S&P 500, 12월 5일",
	} {
		got, removed := f.check(in)
		if show(got) != want || (len(removed) > 0) != strings.Contains(want, "<빠짐>") {
			t.Errorf("%s\n got %s\nwant %s", in, show(got), want)
		}
	}
}

func TestCleanHidesAmountsAndIdentity(t *testing.T) {
	f := newFacts()
	got := f.clean("홍길동입니다. 계좌 123-45-678901, 010-1234-5678, a.b@c.kr. 2026-12-01에 3,000만 원 넣고 1500000 더 넣으면 20%가 되나요? [[F1]] 하지만 원칙은?", "홍길동")
	want := "(이름)입니다. 계좌 (가린 정보), (가린 정보), (가린 정보) 2026-12-01에 [[F1]] 넣고 [[F2]] 더 넣으면 20%가 되나요? [F1] 하지만 원칙은?"
	if got != want {
		t.Errorf("\n got %s\nwant %s", got, want)
	}
	if x, _ := f.get("F1"); x.Value != "3,000만 원" || !x.Amount {
		t.Errorf("%+v", x)
	}
	if a, removed := f.check("[[F1]]은 20%입니다"); len(removed) != 0 || show(a) != "<fact 3,000만 원>은 20%입니다" {
		t.Errorf("%s %v", show(a), removed)
	}
}

func TestQuoteHidesAmounts(t *testing.T) {
	f := newFacts()
	if got := f.quote("알림", "알림", "", "위험자산 72.5%가 상한 60%를 넘었습니다. 2,500,000원만큼 많습니다"); got != "위험자산 [[F1]](= 72.5%)가 상한 [[F2]](= 60%)를 넘었습니다. [[F3]]만큼 많습니다" {
		t.Error(got)
	}
}
