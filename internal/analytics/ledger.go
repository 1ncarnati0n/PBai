package analytics

import (
	"slices"
	"time"

	"github.com/shopspring/decimal"

	"github.com/1ncarnati0n/PBai_backEnd/internal/domain"
)

// LedgerSum adds up settled rows in won; dollars at each row's own rate.
type LedgerSum struct {
	PaidInKRW    decimal.Decimal `json:"paidInKrw" doc:"Deposits from outside; bond redemptions are not counted"`
	WithdrawnKRW decimal.Decimal `json:"withdrawnKrw"`
	NetPaidInKRW decimal.Decimal `json:"netPaidInKrw"`
	DividendsKRW decimal.Decimal `json:"dividendsKrw" doc:"After tax"`
	InterestKRW  decimal.Decimal `json:"interestKrw" doc:"After tax"`
	CostsKRW     decimal.Decimal `json:"costsKrw" doc:"Commissions, fees and taxes, dividend tax included"`
}

type LedgerYear struct {
	Year string `json:"year"`
	LedgerSum
}

// Ledger is the record added up, with what keeps the sums from being whole.
type Ledger struct {
	Total LedgerSum
	Years []LedgerYear // newest first
	// Unconverted counts settled dollar rows without a rate; they are in no sum.
	Unconverted int
	// UnpricedMoves counts securities moved in or out, whose value is unknown.
	UnpricedMoves int
	// UnknownRows counts kinds this version does not know.
	UnknownRows int
	// HiddenAssets: bonds or options still held, which holdings leave out.
	HiddenAssets bool
}

// ComputeLedger adds up the settled rows booked up to asOf.
func ComputeLedger(rows []domain.Transaction, asOf time.Time) Ledger {
	var l Ledger
	years := map[string]*LedgerSum{}
	open := map[string]decimal.Decimal{} // bonds and options by identifier
	for _, t := range rows {
		if t.AssetClass != "" && t.AssetClass != "STOCK" && t.Quantity != nil {
			id := t.ISIN + "/" + t.Code
			switch q := signed(t, *t.Quantity); t.Type {
			case domain.TxBuy, domain.TxSecurityIn:
				open[id] = open[id].Add(q)
			case domain.TxSell, domain.TxSecurityOut:
				open[id] = open[id].Sub(q)
			}
		}
		if !t.Settled || t.At != nil && t.At.After(asOf) {
			continue
		}
		switch t.Type {
		case domain.TxSecurityIn, domain.TxSecurityOut:
			l.UnpricedMoves++
		case domain.TxOther:
			l.UnknownRows++
			continue
		}
		rate := decimal.NewFromInt(1)
		if t.Currency == domain.USD {
			if t.Rate == nil || !t.Rate.IsPositive() {
				if t.Net != nil || !t.Commission.IsZero() || !t.Tax.IsZero() {
					l.Unconverted++
				}
				continue
			}
			rate = *t.Rate
		}
		won := func(v decimal.Decimal) decimal.Decimal { return signed(t, v).Mul(rate) }
		net := won(known(t.Net))
		year := t.Date[:4]
		if years[year] == nil {
			years[year] = &LedgerSum{}
		}
		for _, s := range []*LedgerSum{&l.Total, years[year]} {
			costs := won(t.Commission.Add(t.Tax))
			switch t.Type {
			case domain.TxDeposit:
				if t.AssetClass == "" {
					s.PaidInKRW = s.PaidInKRW.Add(net)
				}
			case domain.TxWithdrawal:
				if t.AssetClass == "" {
					s.WithdrawnKRW = s.WithdrawnKRW.Add(net)
				} else { // tax on a bond, which the row may also repeat as its tax
					costs = net
				}
			case domain.TxDividend:
				s.DividendsKRW = s.DividendsKRW.Add(net)
			case domain.TxInterest:
				s.InterestKRW = s.InterestKRW.Add(net)
			case domain.TxFee:
				costs = net
			}
			s.CostsKRW = s.CostsKRW.Add(costs)
		}
	}
	for _, q := range open {
		l.HiddenAssets = l.HiddenAssets || !q.IsZero()
	}
	l.Total = l.Total.rounded()
	for y, s := range years {
		l.Years = append(l.Years, LedgerYear{y, s.rounded()})
	}
	slices.SortFunc(l.Years, func(a, b LedgerYear) int {
		if a.Year > b.Year {
			return -1
		}
		return 1
	})
	return l
}

func signed(t domain.Transaction, v decimal.Decimal) decimal.Decimal {
	if t.Cancelled {
		return v.Neg()
	}
	return v
}

func (s LedgerSum) rounded() LedgerSum {
	s.NetPaidInKRW = round2(s.PaidInKRW.Sub(s.WithdrawnKRW))
	s.PaidInKRW, s.WithdrawnKRW = round2(s.PaidInKRW), round2(s.WithdrawnKRW)
	s.DividendsKRW, s.InterestKRW, s.CostsKRW = round2(s.DividendsKRW), round2(s.InterestKRW), round2(s.CostsKRW)
	return s
}
