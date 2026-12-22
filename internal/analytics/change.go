package analytics

import (
	"cmp"
	"slices"

	"github.com/shopspring/decimal"

	"github.com/1ncarnati0n/PBai_backEnd/internal/classify"
	"github.com/1ncarnati0n/PBai_backEnd/internal/domain"
)

// Change splits what happened between two complete snapshots of one account.
// priceKrw + fxKrw + otherKrw is exactly totalKrw.
type Change struct {
	FromTotalKRW decimal.Decimal    `json:"fromTotalKrw"`
	ToTotalKRW   decimal.Decimal    `json:"toTotalKrw"`
	TotalKRW     decimal.Decimal    `json:"totalKrw"`
	PriceKRW     decimal.Decimal    `json:"priceKrw" doc:"Price moves of what was held at the start; for won-traded funds this includes any currency effect"`
	FxKRW        decimal.Decimal    `json:"fxKrw" doc:"USD/KRW moves of dollar holdings and dollar cash held at the start"`
	OtherKRW     decimal.Decimal    `json:"otherKrw" doc:"The rest: deposits, withdrawals, dividends, fees, taxes, and price moves after a buy or before a full sale"`
	FromFx       decimal.Decimal    `json:"fromFxUsdKrw"`
	ToFx         decimal.Decimal    `json:"toFxUsdKrw"`
	Cash         []CashChange       `json:"cash"`
	Holdings     []HoldingChange    `json:"holdings" doc:"Largest change first; unchanged holdings are left out"`
	Underlyings  []UnderlyingChange `json:"underlyings" doc:"Exposure of each underlying then and now, both under today's classification; largest move first"`
}

type CashChange struct {
	Currency domain.Currency `json:"currency" enum:"KRW,USD"`
	From     decimal.Decimal `json:"from" doc:"In its own currency"`
	To       decimal.Decimal `json:"to"`
}

// HoldingChange: priceKrw + fxKrw + tradeKrw is exactly changeKrw.
type HoldingChange struct {
	Market       domain.Market   `json:"market" enum:"KR,US"`
	Code         string          `json:"code"`
	Name         string          `json:"name"`
	Status       string          `json:"status" enum:"held,new,sold,restated" doc:"restated: the quantity changed at the same cost, as in a split or reverse split, so it is not a trade"`
	FromQuantity decimal.Decimal `json:"fromQuantity"`
	ToQuantity   decimal.Decimal `json:"toQuantity"`
	ChangeKRW    decimal.Decimal `json:"changeKrw"`
	PriceKRW     decimal.Decimal `json:"priceKrw"`
	FxKRW        decimal.Decimal `json:"fxKrw"`
	TradeKRW     decimal.Decimal `json:"tradeKrw" doc:"Quantity bought or sold at the later price; a full sale at the earlier price, since the later one is unknown"`
}

type UnderlyingChange struct {
	ID        string           `json:"id"`
	Label     string           `json:"label"`
	FromPct   *decimal.Decimal `json:"fromPct" nullable:"true" doc:"Gross exposure; 0 when not held, null when a factor is unknown"`
	ToPct     *decimal.Decimal `json:"toPct" nullable:"true"`
	ChangePct *decimal.Decimal `json:"changePct" nullable:"true" doc:"Percentage points"`
}

// Side is one end of a comparison: the snapshot and what was computed from it.
type Side struct {
	Snapshot  domain.Snapshot
	Analytics Analytics
	Groups    []UnderlyingGroup
}

type position struct {
	market                domain.Market
	code, name            string
	currency              domain.Currency
	quantity, value, cost decimal.Decimal // value and cost in currency
}

func positions(s domain.Snapshot) map[classify.Key]position {
	out := map[classify.Key]position{}
	for _, h := range s.Holdings {
		if h.Quantity.IsZero() {
			continue
		}
		k := classify.KeyOf(h.Market, h.Code)
		p := out[k]
		out[k] = position{h.Market, h.Code, h.Name, h.Currency, p.quantity.Add(h.Quantity), p.value.Add(h.Evaluation), p.cost.Add(h.Purchase)}
	}
	return out
}

// restated: the quantity moved by a tenth or more while the cost stayed the
// same. A buy raises the cost and a sale lowers it in proportion.
func restated(from, to position) bool {
	if !from.cost.IsPositive() || !from.quantity.IsPositive() {
		return false
	}
	moved := func(a, b decimal.Decimal) decimal.Decimal { return b.Sub(a).Abs().Div(a) }
	return moved(from.quantity, to.quantity).GreaterThanOrEqual(decimal.New(1, -1)) &&
		moved(from.cost, to.cost).LessThan(decimal.New(1, -3))
}

// ComputeChange compares two snapshots whose cash and rates are all known; the
// caller checks that. What was held at the start earns the price move at the
// earlier rate and the rate move at the later price; quantity changes are
// valued at the later price and rate. Every residual lands in one place, so
// the parts always add up.
func ComputeChange(from, to Side) Change {
	fx0, fx1 := from.Analytics.FxUSDKRW, to.Analytics.FxUSDKRW
	c := Change{
		FromTotalKRW: from.Analytics.TotalKRW, ToTotalKRW: to.Analytics.TotalKRW,
		TotalKRW: to.Analytics.TotalKRW.Sub(from.Analytics.TotalKRW),
		FromFx:   fx0, ToFx: fx1, Cash: []CashChange{}, Holdings: []HoldingChange{}, Underlyings: []UnderlyingChange{},
	}
	for _, cur := range domain.CashCurrencies {
		a, b := known(cashOf(from.Snapshot, cur)), known(cashOf(to.Snapshot, cur))
		c.Cash = append(c.Cash, CashChange{cur, a, b})
		if cur == domain.USD {
			c.FxKRW = c.FxKRW.Add(a.Mul(fx1.Sub(fx0)))
		}
	}

	before, after := positions(from.Snapshot), positions(to.Snapshot)
	keys := map[classify.Key]bool{}
	for k := range before {
		keys[k] = true
	}
	for k := range after {
		keys[k] = true
	}
	for k := range keys {
		p0, had := before[k]
		p1, has := after[k]
		x := HoldingChange{Status: "held", FromQuantity: p0.quantity, ToQuantity: p1.quantity}
		shown := p1
		if !has {
			shown = p0
		}
		x.Market, x.Code, x.Name = shown.market, shown.code, shown.name

		// kept is what the starting quantity is worth at the later price.
		kept := p0.value
		switch {
		case !had:
			x.Status = "new"
		case !has:
			x.Status = "sold"
		case restated(p0, p1):
			x.Status, kept = "restated", p1.value
		default:
			kept = p1.value
			if !p0.quantity.Equal(p1.quantity) {
				kept = p1.value.Mul(p0.quantity).Div(p1.quantity)
			}
		}
		price := toKRW(kept.Sub(p0.value), shown.currency, fx0)
		var fx decimal.Decimal
		if shown.currency == domain.USD {
			fx = kept.Mul(fx1.Sub(fx0))
		}
		c.PriceKRW, c.FxKRW = c.PriceKRW.Add(price), c.FxKRW.Add(fx)

		x.ChangeKRW = round2(toKRW(p1.value, shown.currency, fx1).Sub(toKRW(p0.value, shown.currency, fx0)))
		x.PriceKRW, x.FxKRW = round2(price), round2(fx)
		if x.Status == "restated" || p0.quantity.Equal(p1.quantity) {
			x.PriceKRW = x.ChangeKRW.Sub(x.FxKRW) // no trade: a rounding rest must not look like one
		}
		x.TradeKRW = x.ChangeKRW.Sub(x.PriceKRW).Sub(x.FxKRW)
		if x.ChangeKRW.IsZero() && x.PriceKRW.IsZero() && x.FxKRW.IsZero() && p0.quantity.Equal(p1.quantity) {
			continue
		}
		c.Holdings = append(c.Holdings, x)
	}
	slices.SortFunc(c.Holdings, func(a, b HoldingChange) int {
		return cmp.Or(b.ChangeKRW.Abs().Cmp(a.ChangeKRW.Abs()), cmp.Compare(a.Market, b.Market), cmp.Compare(a.Code, b.Code))
	})
	c.PriceKRW, c.FxKRW = round2(c.PriceKRW), round2(c.FxKRW)
	c.OtherKRW = c.TotalKRW.Sub(c.PriceKRW).Sub(c.FxKRW)
	c.Underlyings = underlyingChanges(from.Groups, to.Groups)
	return c
}

func underlyingChanges(from, to []UnderlyingGroup) []UnderlyingChange {
	zero := decimal.Zero
	out := []UnderlyingChange{}
	for _, g := range to {
		out = append(out, UnderlyingChange{ID: g.ID, Label: g.Label, FromPct: &zero, ToPct: g.GrossPct})
	}
	for _, g := range from {
		i := slices.IndexFunc(out, func(x UnderlyingChange) bool { return x.ID == g.ID })
		if i < 0 {
			i = len(out)
			out = append(out, UnderlyingChange{ID: g.ID, Label: g.Label, ToPct: &zero})
		}
		out[i].FromPct = g.GrossPct
	}
	for i, x := range out {
		if x.FromPct != nil && x.ToPct != nil {
			out[i].ChangePct = ptr(x.ToPct.Sub(*x.FromPct))
		}
	}
	// An unknown move first: it must not hide at the bottom.
	slices.SortFunc(out, func(a, b UnderlyingChange) int {
		switch {
		case a.ChangePct == nil && b.ChangePct == nil:
			return cmp.Compare(a.ID, b.ID)
		case a.ChangePct == nil:
			return -1
		case b.ChangePct == nil:
			return 1
		}
		return cmp.Or(b.ChangePct.Abs().Cmp(a.ChangePct.Abs()), cmp.Compare(a.ID, b.ID))
	})
	return out
}
