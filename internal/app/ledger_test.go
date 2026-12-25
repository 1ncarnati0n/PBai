package app

import (
	"context"
	"strings"
	"testing"
	"time"

	"github.com/1ncarnati0n/PBai_backEnd/internal/domain"
	"github.com/1ncarnati0n/PBai_backEnd/internal/marketdata/mock"
	"github.com/1ncarnati0n/PBai_backEnd/internal/storage/sqlite"
)

// recorded changes the mock's record and counts the reads.
type recorded struct {
	*mock.Provider
	change func([]domain.Transaction) []domain.Transaction
	reads  int
}

func (r *recorded) Transactions(ctx context.Context, ref string) ([]domain.Transaction, bool, error) {
	r.reads++
	rows, truncated, err := r.Provider.Transactions(ctx, ref)
	if r.change != nil {
		rows = r.change(rows)
	}
	return rows, truncated, err
}

func TestLedgerGain(t *testing.T) {
	last := func(change func(*domain.Transaction)) func([]domain.Transaction) []domain.Transaction {
		return func(rows []domain.Transaction) []domain.Transaction {
			x := rows[len(rows)-1] // the first deposit
			change(&x)
			return append(rows, x)
		}
	}
	for name, c := range map[string]struct {
		provider     func(*mock.Provider)
		change       func([]domain.Transaction) []domain.Transaction
		state        GateState
		gain, reason string
	}{
		// 38,883,100 now, 34,673,660 put in.
		"whole":        {nil, nil, Allowed, "4209440", ""},
		"missing cash": {func(p *mock.Provider) { p.CashFails = map[domain.Currency]bool{domain.USD: true} }, nil, Withheld, "", "USD"},
		"no rate":      {nil, last(func(x *domain.Transaction) { x.Currency = domain.USD }), Withheld, "", "환율이 없는"},
		"bond held":    {nil, last(func(x *domain.Transaction) { x.Type, x.AssetClass, x.Quantity = domain.TxBuy, "BOND", won(1) }), Withheld, "", "채권"},
		"moved in":     {nil, last(func(x *domain.Transaction) { x.Type, x.Net = domain.TxSecurityIn, nil }), Estimated, "4209440", "1건"},
		"deposit after the snapshot": {nil, last(func(x *domain.Transaction) {
			at := time.Now().Add(time.Hour)
			x.At = &at
		}), Allowed, "4209440", ""},
	} {
		m := mock.New()
		if c.provider != nil {
			c.provider(m)
		}
		port, _, id := newService(t, m)
		must(t)(port.Capture(ctx, id))
		r := &recorded{Provider: m, change: c.change}
		s := NewLedger(r, port, NewSecurities(m, m, port.store.(*sqlite.Store)))
		v, err := s.Read(ctx, id)
		if err != nil {
			t.Fatal(name, err)
		}
		g := v.Gain
		if g.Decision.State != c.state || !strings.Contains(g.Decision.Reason, c.reason) || (g.GainKRW == nil) != (c.gain == "") || g.GainKRW != nil && g.GainKRW.String() != c.gain {
			t.Errorf("%s: %+v, gain %v", name, g.Decision, g.GainKRW)
		}
		// A second look within the minute does not ask the broker again.
		if _, err := s.Read(ctx, id); err != nil || r.reads != 1 {
			t.Errorf("%s: %d reads, %v", name, r.reads, err)
		}
	}
}

func TestLedgerNamesAndFees(t *testing.T) {
	m := mock.New()
	port, _, id := newService(t, m)
	must(t)(port.Capture(ctx, id))
	v, err := NewLedger(m, port, NewSecurities(m, m, port.store.(*sqlite.Store))).Read(ctx, id)
	if err != nil {
		t.Fatal(err)
	}
	if e := v.Entries[len(v.Entries)-2]; e.Name != "삼성전자" && e.Name != "TIGER 미국S&P500" {
		t.Errorf("name = %q", e.Name)
	}
	if len(v.Fees) != 2 || len(v.Years) != 2 || len(v.Notices) != 0 {
		t.Errorf("view = %+v", v)
	}
}

// Snapshots from before the figures were read stay unknown, never zero.
func TestDailyProfitIsWholeOrUnknown(t *testing.T) {
	port, _, id := newService(t, mock.New())
	v := must(t)(port.Capture(ctx, id))
	if v = must(t)(port.Latest(ctx, id)); v.DailyProfitLossKRW == nil || v.DailyProfitLossKRW.String() != "118100" || v.ProfitLossAfterCostKRW == nil {
		t.Errorf("daily = %v, after cost = %v", v.DailyProfitLossKRW, v.ProfitLossAfterCostKRW)
	}
	snap, err := port.store.Snapshot(ctx, v.SnapshotID)
	if err != nil {
		t.Fatal(err)
	}
	snap.ID, snap.CapturedAt, snap.Holdings[3].DailyProfitLoss = "old", snap.CapturedAt.Add(time.Second), nil
	if err := port.store.AddSnapshot(ctx, snap); err != nil {
		t.Fatal(err)
	}
	if v = must(t)(port.Latest(ctx, id)); v.SnapshotID != "old" || v.DailyProfitLossKRW != nil || v.DailyProfitLossRatePct != nil {
		t.Errorf("one unknown: %v", v.DailyProfitLossKRW)
	}
}
