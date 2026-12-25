package agent

import (
	"fmt"
	"regexp"
	"slices"
	"strconv"
	"strings"
	"unicode"
	"unicode/utf8"

	"github.com/shopspring/decimal"
)

// Fact is one figure the server computed. The model cites its ID; the server
// writes the value into the answer.
type Fact struct {
	ID     string `json:"id"`
	Label  string `json:"label"`
	Value  string `json:"value"`
	Amount bool   `json:"amount" doc:"An amount of money: its value was not sent to the model"`
	Source string `json:"source" doc:"Where it comes from"`
	AsOf   string `json:"asOf" doc:"Korean day; may be empty"`
}

// Segment is a piece of an answer.
type Segment struct {
	Kind string `json:"kind" enum:"text,fact,example,removed" doc:"fact: the server's figure. example: a made-up one, marked so. removed: a figure without evidence stood here"`
	Text string `json:"text" doc:"Empty when removed"`
	Fact string `json:"fact" doc:"Id of the fact; empty for other kinds"`
}

// facts are the figures of one run.
type facts struct {
	list  []Fact
	known map[string]bool // figures inside names and the question, which may be repeated
}

func newFacts() *facts { return &facts{known: map[string]bool{}} }

func (f *facts) add(x Fact) string {
	x.ID = "F" + strconv.Itoa(len(f.list)+1)
	f.list = append(f.list, x)
	return x.ID
}

func (f *facts) get(id string) (Fact, bool) {
	i := slices.IndexFunc(f.list, func(x Fact) bool { return x.ID == id })
	if i < 0 {
		return Fact{}, false
	}
	return f.list[i], true
}

const (
	digits  = `\p{Nd}+(?:[.,]\p{Nd}+)*`
	large   = `(?:천만|백만|십만|천억|백억|십억|조|억|만|천|백)`
	amount  = digits + `(?:\s*` + large + `(?:\s*` + digits + `)?)*`
	spelled = `[일이삼사오육륙칠팔구십백천만억조]`
	money   = `(?:[₩$€¥￦＄]\s*` + amount + `)` +
		`|(?:` + amount + `\s*(?:원|달러|불|유로|엔|KRW|USD|won|dollars?))` +
		`|(?:` + digits + `\s*` + large + `(?:\s*` + digits + `\s*` + large + `?)*)` +
		`|(?:` + spelled + `{2,}\s?(?:원|달러))|(?:[십백천만억조]\s?(?:원|달러))` +
		`|(?:\p{Nd}{1,3}(?:,\p{Nd}{3})+(?:\.\p{Nd}+)?)`
	rate = `(?:[-+−]?` + digits + `\s*(?:%p|%|％|퍼센트|프로|포인트|배|bp))|(?:` + spelled + `+\s?퍼센트)`
	bare = `(?:\p{Nd}+\.\p{Nd}+)|(?:\p{Nd}{5,})`
)

var (
	moneyRE   = regexp.MustCompile(`(?i)` + money)
	figureRE  = regexp.MustCompile(`(?i)` + money + `|` + rate + `|` + bare)
	refRE     = regexp.MustCompile(`\[\[\s*(F\p{Nd}+|예:[^\[\]]{1,40})\s*\]\]`)
	bracketRE = regexp.MustCompile(`\[\[[^\[\]]*\]\]`)
	surelyRE  = regexp.MustCompile(`[,.]|\p{Nd}{5,}`)
	longRE    = regexp.MustCompile(`\p{Nd}{5,}`)
	dateRE    = regexp.MustCompile(`^\p{Nd}{4}-\p{Nd}{2}(?:-\p{Nd}{2})?$`)
	// Runs of digits as long as an account or a phone number, and mail addresses.
	secretRE = regexp.MustCompile(`\p{Nd}[\p{Nd}\-]{6,}\p{Nd}|[\w.+-]+@[\w-]+\.[\w.-]+`)
)

// Words that begin with a unit, by what follows it: 백테스트, 조건, 엔비디아, 배당.
var notUnit = map[string]string{"백": "테", "조": "건합정", "만": "큼", "억": "제", "천": "천", "엔": "비", "불": "안", "배": "당", "원": "칙", "프로": "그필"}

// find gives the figures in s, leaving out words that only look like one.
func find(re *regexp.Regexp, s string) [][]int {
	return slices.DeleteFunc(re.FindAllStringIndex(s, -1), func(m []int) bool {
		x := s[m[0]:m[1]]
		before, _ := utf8.DecodeLastRuneInString(s[:m[0]])
		after, _ := utf8.DecodeRuneInString(s[m[1]:])
		if !strings.ContainsFunc(x, unicode.IsDigit) { // 하지만 원칙은, 만일 원하면
			return unicode.Is(unicode.Hangul, before) && !strings.ContainsRune("수몇", before) ||
				strings.HasSuffix(x, "원") && strings.ContainsRune("하했래칙인화금리천본유형활", after) && after != utf8.RuneError
		}
		if surelyRE.MatchString(x) {
			return false
		}
		for unit, next := range notUnit {
			if strings.HasSuffix(x, unit) && after != utf8.RuneError && strings.ContainsRune(next, after) {
				return true
			}
		}
		return false
	})
}

func replace(re *regexp.Regexp, s string, by func(string) string) string {
	var b strings.Builder
	at := 0
	for _, m := range find(re, s) {
		b.WriteString(s[at:m[0]] + by(s[m[0]:m[1]]))
		at = m[1]
	}
	return b.String() + s[at:]
}

// same writes a figure so that spacing and signs do not tell two apart.
func same(s string) string {
	return strings.NewReplacer(" ", "", "−", "-", "％", "%", "퍼센트", "%", "프로", "%", "+", "").Replace(s)
}

// allow lets the model repeat the figures in s, a text it was given as it is.
func (f *facts) allow(s string) {
	for _, x := range find(figureRE, s) {
		f.known[same(s[x[0]:x[1]])] = true
	}
}

// quote turns every figure of one of the server's own sentences into a fact,
// so that it can be cited, and hides the amounts.
func (f *facts) quote(label, source, asOf, s string) string {
	return replace(figureRE, s, func(x string) string {
		hide := moneyRE.MatchString(x)
		id := f.add(Fact{Label: label, Value: strings.TrimSpace(x), Amount: hide, Source: source, AsOf: asOf})
		if hide {
			return "[[" + id + "]]"
		}
		return fmt.Sprintf("[[%s]](= %s)", id, strings.TrimSpace(x))
	})
}

// clean prepares what the user typed: amounts become facts, and what could
// identify them is taken out.
func (f *facts) clean(s, name string) string {
	s = strings.NewReplacer("[[", "[", "]]", "]").Replace(s)
	hide := func(x string) string {
		return "[[" + f.add(Fact{Label: "질문에 쓴 금액", Value: strings.TrimSpace(x), Amount: true, Source: "질문"}) + "]]"
	}
	s = replace(moneyRE, s, hide)
	s = secretRE.ReplaceAllStringFunc(s, func(x string) string {
		if dateRE.MatchString(x) {
			return x
		}
		return "(가린 정보)"
	})
	s = longRE.ReplaceAllStringFunc(s, hide) // an amount without its unit, most likely
	if name = strings.TrimSpace(name); len([]rune(name)) > 1 {
		s = strings.ReplaceAll(s, name, "(이름)")
	}
	f.allow(bracketRE.ReplaceAllString(s, " "))
	return s
}

// check takes an answer apart. Figures come only from facts, from examples the
// model marked as such, or from the question; any other is removed and listed.
func (f *facts) check(answer string) (out []Segment, removed []string) {
	add := func(s Segment) {
		if s.Kind == "text" {
			if s.Text == "" {
				return
			}
			if n := len(out); n > 0 && out[n-1].Kind == "text" {
				out[n-1].Text += s.Text
				return
			}
		}
		out = append(out, s)
	}
	plain := func(s string) {
		at := 0
		for _, m := range find(figureRE, s) {
			if f.known[same(s[m[0]:m[1]])] {
				continue
			}
			add(Segment{Kind: "text", Text: s[at:m[0]]})
			add(Segment{Kind: "removed"})
			removed = append(removed, s[m[0]:m[1]])
			at = m[1]
		}
		add(Segment{Kind: "text", Text: s[at:]})
	}
	at := 0
	for _, m := range bracketRE.FindAllStringIndex(answer, -1) {
		before, ref := answer[at:m[0]], answer[m[0]:m[1]]
		plain(before)
		at = m[1]
		g := refRE.FindStringSubmatch(ref)
		if g == nil {
			add(Segment{Kind: "removed"})
			removed = append(removed, ref)
			continue
		}
		if text, ok := strings.CutPrefix(g[1], "예:"); ok {
			add(Segment{Kind: "example", Text: strings.TrimSpace(text)})
			continue
		}
		x, ok := f.get(g[1])
		if !ok {
			add(Segment{Kind: "removed"})
			removed = append(removed, ref)
			continue
		}
		add(Segment{Kind: "fact", Text: x.Value, Fact: x.ID})
		for _, unit := range []string{"%p", "%", "원"} { // the value has its unit already
			if strings.HasSuffix(x.Value, unit) && strings.HasPrefix(answer[at:], unit) {
				at += len(unit)
				break
			}
		}
	}
	plain(answer[at:])
	return out, removed
}

// plainText is an answer as a later question of the conversation shows it to
// the model: amounts stay hidden.
func plainText(answer []Segment, cited []Fact) string {
	var b strings.Builder
	for _, s := range answer {
		switch s.Kind {
		case "removed":
			b.WriteString("(근거 없는 숫자)")
		case "fact":
			if i := slices.IndexFunc(cited, func(x Fact) bool { return x.ID == s.Fact }); i < 0 || cited[i].Amount {
				b.WriteString("(금액)")
				continue
			}
			b.WriteString(s.Text)
		default:
			b.WriteString(s.Text)
		}
	}
	return b.String()
}

func signed(d decimal.Decimal) string { return strings.Replace(d.Round(2).String(), "-", "−", 1) }

func won(d decimal.Decimal) string {
	s := d.Round(0).Abs().String()
	for i := len(s) - 3; i > 0; i -= 3 {
		s = s[:i] + "," + s[i:]
	}
	if d.Round(0).IsNegative() {
		s = "−" + s
	}
	return s + "원"
}
