package analytics

import (
	"cmp"
	"slices"

	"github.com/shopspring/decimal"

	"github.com/1ncarnati0n/PBai_backEnd/internal/classify"
	"github.com/1ncarnati0n/PBai_backEnd/internal/domain"
)

// Underlyings puts holdings that follow the same thing together, across tracks.
type Underlyings struct {
	Groups  []UnderlyingGroup `json:"groups" doc:"Largest exposure first; cash is not a group"`
	Choices []classify.Asset  `json:"choices" doc:"What a holding may be assigned to: the known assets, then the securities held or followed here"`
}

type UnderlyingGroup struct {
	ID        string             `json:"id" doc:"An asset such as silver, or a security such as US:RGTI"`
	Label     string             `json:"label"`
	ValueKRW  decimal.Decimal    `json:"valueKrw"`
	WeightPct decimal.Decimal    `json:"weightPct" doc:"Value as a share of total assets, each holding counted once"`
	GrossPct  *decimal.Decimal   `json:"grossPct" nullable:"true" doc:"Sum of |factor| x value as a share of total assets; null when a factor is unknown"`
	NetPct    *decimal.Decimal   `json:"netPct" nullable:"true" doc:"As grossPct, with inverse funds subtracted"`
	Members   []UnderlyingMember `json:"members"`
}

type UnderlyingMember struct {
	Market      domain.Market    `json:"market" enum:"KR,US"`
	Code        string           `json:"code"`
	Name        string           `json:"name"`
	Basis       string           `json:"basis" enum:"manual,rule,self" doc:"Who decided the group: the user, the rules, or neither (it stands for itself)"`
	WeightPct   decimal.Decimal  `json:"weightPct"`
	Leverage    *decimal.Decimal `json:"leverage" nullable:"true"`
	ExposurePct *decimal.Decimal `json:"exposurePct" nullable:"true"`
}

// GroupByUnderlying groups the holdings of a. manual wins over the rules. It
// does not look inside funds: an index fund holding a share the account also
// holds stays a separate group.
func GroupByUnderlying(a Analytics, manual map[classify.Key]string) Underlyings {
	assigned := map[string]string{} // security ID → what it follows
	labels := map[string]string{}
	basis := map[string]string{}
	for k, id := range manual { // also what is not held here, so two snapshots group alike
		assigned[k.ID()] = id
	}
	for _, h := range a.Holdings {
		k := classify.KeyOf(h.Market, h.Code)
		labels[k.ID()] = h.Name
		if id, ok := manual[k]; ok {
			assigned[k.ID()], basis[k.ID()] = id, "manual"
			continue
		}
		id, byRule := classify.Underlying(k, h.Name)
		assigned[k.ID()], basis[k.ID()] = id, "self"
		if byRule {
			basis[k.ID()] = "rule"
		}
	}
	assets := classify.Assets()
	for _, x := range assets {
		labels[x.ID] = x.Label
	}

	type sum struct {
		value, gross, net decimal.Decimal
		unknown           bool
		members           []UnderlyingMember
	}
	sums := map[string]*sum{}
	for _, h := range a.Holdings {
		self := classify.KeyOf(h.Market, h.Code).ID()
		id := follow(assigned, self)
		g := sums[id]
		if g == nil {
			g = &sum{}
			sums[id] = g
		}
		g.value = g.value.Add(h.EvaluationKRW)
		if h.Leverage == nil {
			g.unknown = true
		} else {
			g.gross = g.gross.Add(h.EvaluationKRW.Mul(h.Leverage.Abs()))
			g.net = g.net.Add(h.EvaluationKRW.Mul(*h.Leverage))
		}
		g.members = append(g.members, UnderlyingMember{
			Market: h.Market, Code: h.Code, Name: h.Name, Basis: basis[self],
			WeightPct: h.PortfolioWeightPct, Leverage: h.Leverage, ExposurePct: h.ExposurePct,
		})
	}

	out := Underlyings{Groups: make([]UnderlyingGroup, 0, len(sums)), Choices: assets}
	for id, g := range sums {
		x := UnderlyingGroup{ID: id, Label: labels[id], ValueKRW: g.value, WeightPct: pct(g.value, a.TotalKRW), Members: g.members}
		if _, known := labels[id]; !known { // followed but not held: only its code is known
			labels[id] = id[len("KR:"):]
			x.Label = labels[id]
		}
		if !g.unknown {
			x.GrossPct, x.NetPct = ptr(pct(g.gross, a.TotalKRW)), ptr(pct(g.net, a.TotalKRW))
		}
		out.Groups = append(out.Groups, x)
	}
	size := func(g UnderlyingGroup) decimal.Decimal {
		if g.GrossPct != nil {
			return *g.GrossPct
		}
		return g.WeightPct
	}
	slices.SortFunc(out.Groups, func(x, y UnderlyingGroup) int {
		return cmp.Or(size(y).Cmp(size(x)), cmp.Compare(x.ID, y.ID))
	})

	var securities []classify.Asset
	for id, label := range labels {
		if !slices.ContainsFunc(assets, func(x classify.Asset) bool { return x.ID == id }) {
			securities = append(securities, classify.Asset{ID: id, Label: label})
		}
	}
	slices.SortFunc(securities, func(x, y classify.Asset) int {
		return cmp.Or(cmp.Compare(x.Label, y.Label), cmp.Compare(x.ID, y.ID))
	})
	out.Choices = append(out.Choices, securities...)
	return out
}

// follow walks from a security to the end of what it follows, so a fund on a
// share joins the group the share was moved to. A loop, which the user can
// make by hand, ends at its smallest ID and so is one group.
func follow(assigned map[string]string, id string) string {
	var path []string
	for {
		if i := slices.Index(path, id); i >= 0 {
			return slices.Min(path[i:])
		}
		path = append(path, id)
		next, held := assigned[id]
		if !held {
			return id
		}
		id = next
	}
}
