package mock

import (
	"context"
	"math"
	"math/rand/v2"
	"time"

	"github.com/1ncarnati0n/PBai_backEnd/internal/domain"
	"github.com/1ncarnati0n/PBai_backEnd/internal/marketdata"
)

// History invents a repeatable market of weekdays from 2000 to November 2026.
// Its numbers say nothing about real ones.
func (p *Provider) History(ctx context.Context) ([]domain.HistorySet, error) {
	r := rand.New(rand.NewPCG(2000, 1))
	points := map[domain.HistoryKey][]domain.HistoryPoint{}
	add := func(k domain.HistoryKey, day time.Time, v float64) {
		points[k] = append(points[k], domain.HistoryPoint{Date: day.Format(time.DateOnly), Value: math.Round(v*100) / 100})
	}
	yield, won := 5.0, 1150.0
	for day := time.Date(2000, 1, 1, 0, 0, 0, 0, time.UTC); day.Before(time.Date(2026, 12, 1, 0, 0, 0, 0, time.UTC)); day = day.AddDate(0, 0, 1) {
		if day.Day() == 1 {
			add(domain.HistoryBill, day, 0.15)
		}
		if day.Weekday() == time.Saturday || day.Weekday() == time.Sunday {
			continue
		}
		world := r.NormFloat64()
		yield = math.Min(9, math.Max(0.5, yield+r.NormFloat64()*0.04))
		won = math.Min(1800, math.Max(850, won*(1+r.NormFloat64()*0.005)))
		add(domain.HistoryUSExcess, day, 0.03+world*0.8+r.NormFloat64()*0.6)
		add(domain.HistoryExUSExcess, day, 0.02+world*0.7+r.NormFloat64()*0.7)
		add(domain.HistoryUS10Y, day, yield)
		add(domain.HistoryUSDKRW, day, won)
	}
	var out []domain.HistorySet
	for _, k := range domain.HistoryKeys {
		s := domain.HistorySet{Key: k, Provider: "mock", Source: "모의 자료", Points: points[k]}
		if err := marketdata.CheckHistory(s); err != nil {
			return nil, err
		}
		out = append(out, s)
	}
	return out, nil
}
