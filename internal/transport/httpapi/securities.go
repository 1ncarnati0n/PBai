package httpapi

import (
	"context"
	"net/http"
	"time"

	"github.com/danielgtaylor/huma/v2"

	"github.com/1ncarnati0n/PBai_backEnd/internal/app"
	"github.com/1ncarnati0n/PBai_backEnd/internal/domain"
)

type SearchOutput struct {
	Body app.SearchResult
}

type WatchItemBody struct {
	Market  domain.Market `json:"market" enum:"KR,US"`
	Code    string        `json:"code"`
	Name    string        `json:"name"`
	AddedAt time.Time     `json:"addedAt"`
}

type WatchlistOutput struct {
	Body struct {
		Items []WatchItemBody `json:"items" doc:"In the user's order; a new item goes last"`
	}
}

type orderInput struct {
	Body struct {
		Items []WatchKeyBody `json:"items" maxItems:"1000" doc:"Every item of the watchlist once, in the new order"`
	}
}

type WatchKeyBody struct {
	Market domain.Market `json:"market" enum:"KR,US"`
	Code   string        `json:"code" pattern:"^[A-Za-z0-9.-]{1,16}$"`
}

type QuotesOutput struct {
	Body app.Quotes
}

type searchInput struct {
	Query string `query:"q" required:"true" minLength:"1" maxLength:"50" doc:"Part of a name, or the start of a code"`
}

func registerSecurities(api huma.API, d Deps) {
	// Every call answers with the whole list, so a client never has to merge.
	list := func(ctx context.Context, err error) (*WatchlistOutput, error) {
		if err != nil {
			return nil, problem(ctx, err)
		}
		items, err := d.Securities.Watchlist(ctx)
		if err != nil {
			return nil, problem(ctx, err)
		}
		out := &WatchlistOutput{}
		out.Body.Items = make([]WatchItemBody, len(items))
		for i, w := range items {
			out.Body.Items[i] = WatchItemBody(w)
		}
		return out, nil
	}

	huma.Register(api, huma.Operation{
		OperationID: "searchSecurities", Method: http.MethodGet, Path: "/api/v1/securities",
		Summary: "Search listed securities by code or name", Tags: []string{"watchlist"},
	}, func(ctx context.Context, in *searchInput) (*SearchOutput, error) {
		r, err := d.Securities.Search(ctx, in.Query)
		if err != nil {
			return nil, problem(ctx, err)
		}
		return &SearchOutput{Body: r}, nil
	})

	huma.Register(api, huma.Operation{
		OperationID: "getWatchlist", Method: http.MethodGet, Path: "/api/v1/watchlist",
		Summary: "The watchlist", Tags: []string{"watchlist"},
	}, func(ctx context.Context, _ *struct{}) (*WatchlistOutput, error) {
		return list(ctx, nil)
	})

	huma.Register(api, huma.Operation{
		OperationID: "addToWatchlist", Method: http.MethodPut, Path: "/api/v1/watchlist/{market}/{code}",
		Summary: "Add a listed security; adding it again changes nothing", Tags: []string{"watchlist"},
	}, func(ctx context.Context, in *SymbolInput) (*WatchlistOutput, error) {
		return list(ctx, d.Securities.Watch(ctx, domain.Market(in.Market), in.Code))
	})

	huma.Register(api, huma.Operation{
		OperationID: "removeFromWatchlist", Method: http.MethodDelete, Path: "/api/v1/watchlist/{market}/{code}",
		Summary: "Remove a security; stored charts stay", Tags: []string{"watchlist"},
	}, func(ctx context.Context, in *SymbolInput) (*WatchlistOutput, error) {
		return list(ctx, d.Securities.Unwatch(ctx, domain.Market(in.Market), in.Code))
	})

	huma.Register(api, huma.Operation{
		OperationID: "reorderWatchlist", Method: http.MethodPut, Path: "/api/v1/watchlist",
		Summary: "Put the watchlist in a new order; 409 when it does not name exactly the current items", Tags: []string{"watchlist"},
	}, func(ctx context.Context, in *orderInput) (*WatchlistOutput, error) {
		order := make([]domain.WatchKey, len(in.Body.Items))
		for i, k := range in.Body.Items {
			order[i] = domain.WatchKey(k)
		}
		return list(ctx, d.Securities.Reorder(ctx, order))
	})

	huma.Register(api, huma.Operation{
		OperationID: "readWatchlistQuotes", Method: http.MethodPost, Path: "/api/v1/watchlist/quotes",
		Summary: "Current prices of the watchlist, read from the provider and not stored", Tags: []string{"watchlist"},
	}, func(ctx context.Context, _ *struct{}) (*QuotesOutput, error) {
		q, err := d.Securities.WatchQuotes(ctx)
		if err != nil {
			return nil, problem(ctx, err)
		}
		return &QuotesOutput{Body: q}, nil
	})
}
