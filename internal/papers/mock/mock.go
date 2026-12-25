// Package mock is an invented index of papers, for trying the screens.
package mock

import (
	"context"
	"time"

	"github.com/1ncarnati0n/PBai_backEnd/internal/domain"
)

type Index struct{}

func New() Index { return Index{} }

const page = "https://example.com/invented"

var papers = []domain.Paper{
	{ID: "doi:10.0000/pbai.trend", Title: "Invented Paper on Trend Rules", Venue: "지어낸 학술지", Published: "2026-11-02", Kind: "journal",
		Abstract: "This abstract is invented for testing. A ten-month moving average rule reduced the drawdown of a stock and bond portfolio, at the cost of a lower return in rising markets."},
	{ID: "arxiv:0000.00001", Title: "Invented Preprint on Rebalancing", Venue: "arXiv", Published: "2026-12-01", Kind: "preprint",
		Abstract: "This abstract is invented for testing. Yearly rebalancing kept the risk of a mixed portfolio close to its target with little trading."},
	{ID: "isbn:9780000000002", Title: "Invented Book on Saving", Venue: "지어낸 출판사", Published: "2020", Kind: "book"},
	{ID: "doi:10.0000/pbai.withdrawn", Title: "Invented Paper That Was Withdrawn", Venue: "지어낸 학술지", Published: "2025-01-02", Kind: "journal",
		Abstract: "This abstract is invented for testing. Its results could not be reproduced and the paper was withdrawn.", Retracted: true},
}

func (Index) Recent(context.Context, time.Time) ([]domain.Paper, error) {
	out := make([]domain.Paper, 2)
	for i := range out {
		out[i] = papers[i]
		out[i].Authors, out[i].URL = []string{"지어낸 저자"}, page
	}
	return out, nil
}

func (Index) Find(_ context.Context, id string) (domain.Paper, error) {
	for _, p := range papers {
		if p.ID == id {
			p.Authors, p.URL = []string{"지어낸 저자"}, page
			return p, nil
		}
	}
	return domain.Paper{}, domain.ErrNotFound
}
