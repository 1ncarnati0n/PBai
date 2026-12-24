package httpapi

import (
	"context"
	"net/http"
	"time"

	"github.com/danielgtaylor/huma/v2"
	"github.com/shopspring/decimal"

	"github.com/1ncarnati0n/PBai_backEnd/internal/app"
	"github.com/1ncarnati0n/PBai_backEnd/internal/domain"
)

type PortfolioOutput struct {
	Body app.PortfolioView
}

type AccountBody struct {
	ID        string    `json:"id"`
	Masked    string    `json:"masked" doc:"Masked account number for display"`
	CreatedAt time.Time `json:"createdAt"`
}

type AccountsOutput struct {
	Body struct {
		Accounts []AccountBody `json:"accounts"`
	}
}

type accountInput struct {
	Account string `path:"account" maxLength:"64" doc:"Account id from listAccounts"`
}

type snapshotInput struct {
	ID string `path:"id" maxLength:"64" doc:"Snapshot id"`
}

type HistoryOutput struct {
	Body app.HistoryView
}

type LedgerOutput struct {
	Body app.LedgerView
}

type changeInput struct {
	ID   string `path:"id" maxLength:"64" doc:"Snapshot id"`
	From string `query:"from" maxLength:"64" doc:"Earlier snapshot id; empty picks the last complete one of an earlier Korean day"`
}

type ChangeOutput struct {
	Body app.ChangeView
}

type assumeInput struct {
	ID   string `path:"id" maxLength:"64" doc:"Snapshot id"`
	Body struct {
		Assumptions []domain.AssignedClassification `json:"assumptions" maxItems:"100" doc:"Applied over saved classifications for this response only"`
	}
}

type ClassificationsOutput struct {
	Body struct {
		Classifications []domain.AssignedClassification `json:"classifications"`
	}
}

type ClassificationOutput struct {
	Body domain.AssignedClassification
}

type classificationKey struct {
	Market string `path:"market" enum:"KR,US"`
	Code   string `path:"code" pattern:"^[A-Za-z0-9.-]{1,16}$" doc:"Code as listed; stored in upper case"`
}

type putClassificationInput struct {
	Market string `path:"market" enum:"KR,US"`
	Code   string `path:"code" pattern:"^[A-Za-z0-9.-]{1,16}$" doc:"Code as listed; stored in upper case"`
	Body   struct {
		AssetClass domain.AssetClass `json:"assetClass" enum:"kr_equity,kr_listed_global_etf,us_equity,us_etf"`
		FxExposure domain.FxExposure `json:"fxExposure" enum:"krw_pure,krw_hedged_global,krw_unhedged_global,usd_direct"`
	}
}

type putUnderlyingInput struct {
	Market string `path:"market" enum:"KR,US"`
	Code   string `path:"code" pattern:"^[A-Za-z0-9.-]{1,16}$" doc:"Code as listed; stored in upper case"`
	Body   struct {
		Underlying string `json:"underlying" maxLength:"40" doc:"An id from underlyings.choices, or a security such as US:RGTI"`
	}
}

type UnderlyingOutput struct {
	Body domain.AssignedUnderlying
}

type putLimitInput struct {
	Body struct {
		Underlying string `json:"underlying" maxLength:"40" doc:"An underlying's id, or default for every one without its own limit"`
		MaxPct     string `json:"maxPct" pattern:"^[0-9]{1,3}([.][0-9]{1,2})?$" doc:"Percent of total assets, above 0 and at most 500"`
	}
}

type deleteLimitInput struct {
	Underlying string `query:"underlying" required:"true" maxLength:"40"`
}

func registerPortfolio(api huma.API, d Deps) {
	view := func(ctx context.Context, v app.PortfolioView, err error) (*PortfolioOutput, error) {
		if err != nil {
			return nil, problem(ctx, err)
		}
		return &PortfolioOutput{Body: v}, nil
	}

	huma.Register(api, huma.Operation{
		OperationID: "getPortfolio", Method: http.MethodGet, Path: "/api/v1/portfolio",
		Summary: "Latest stored portfolio of the first account; captures one only if none exists", Tags: []string{"portfolio"},
	}, func(ctx context.Context, _ *struct{}) (*PortfolioOutput, error) {
		v, err := d.Portfolio.Current(ctx)
		return view(ctx, v, err)
	})

	huma.Register(api, huma.Operation{
		OperationID: "listAccounts", Method: http.MethodGet, Path: "/api/v1/accounts",
		Summary: "Accounts of this server's data source", Tags: []string{"portfolio"},
	}, func(ctx context.Context, _ *struct{}) (*AccountsOutput, error) {
		accounts, err := d.Portfolio.Accounts(ctx)
		if err != nil {
			return nil, problem(ctx, err)
		}
		out := &AccountsOutput{}
		out.Body.Accounts = make([]AccountBody, len(accounts))
		for i, a := range accounts {
			out.Body.Accounts[i] = AccountBody{ID: a.ID, Masked: a.Masked, CreatedAt: a.CreatedAt}
		}
		return out, nil
	})

	huma.Register(api, huma.Operation{
		OperationID: "captureSnapshot", Method: http.MethodPost, Path: "/api/v1/accounts/{account}/snapshots",
		Summary: "Read the account from the provider and store a new snapshot", Tags: []string{"portfolio"},
		DefaultStatus: http.StatusCreated,
	}, func(ctx context.Context, in *accountInput) (*PortfolioOutput, error) {
		v, err := d.Portfolio.Capture(ctx, in.Account)
		return view(ctx, v, err)
	})

	huma.Register(api, huma.Operation{
		OperationID: "getLatestAnalytics", Method: http.MethodGet, Path: "/api/v1/accounts/{account}/analytics/latest",
		Summary: "Analytics of the account's newest stored snapshot", Tags: []string{"portfolio"},
	}, func(ctx context.Context, in *accountInput) (*PortfolioOutput, error) {
		v, err := d.Portfolio.Latest(ctx, in.Account)
		return view(ctx, v, err)
	})

	huma.Register(api, huma.Operation{
		OperationID: "getAccountHistory", Method: http.MethodGet, Path: "/api/v1/accounts/{account}/history",
		Summary: "Total assets and exposures over time, one point per Korean day", Tags: []string{"portfolio"},
	}, func(ctx context.Context, in *accountInput) (*HistoryOutput, error) {
		v, err := d.Portfolio.History(ctx, in.Account)
		if err != nil {
			return nil, problem(ctx, err)
		}
		return &HistoryOutput{Body: v}, nil
	})

	huma.Register(api, huma.Operation{
		OperationID: "getAccountLedger", Method: http.MethodGet, Path: "/api/v1/accounts/{account}/ledger",
		Summary: "Deposits, dividends, costs and trades since the account was opened, read from the provider and not stored", Tags: []string{"portfolio"},
	}, func(ctx context.Context, in *accountInput) (*LedgerOutput, error) {
		v, err := d.Ledger.Read(ctx, in.Account)
		if err != nil {
			return nil, problem(ctx, err)
		}
		return &LedgerOutput{Body: v}, nil
	})

	huma.Register(api, huma.Operation{
		OperationID: "getSnapshotAnalytics", Method: http.MethodGet, Path: "/api/v1/snapshots/{id}/analytics",
		Summary: "Analytics of one stored snapshot", Tags: []string{"portfolio"},
	}, func(ctx context.Context, in *snapshotInput) (*PortfolioOutput, error) {
		v, err := d.Portfolio.Snapshot(ctx, in.ID, nil)
		return view(ctx, v, err)
	})

	huma.Register(api, huma.Operation{
		OperationID: "getSnapshotChange", Method: http.MethodGet, Path: "/api/v1/snapshots/{id}/change",
		Summary: "What changed since an earlier snapshot, split into price, currency and the rest", Tags: []string{"portfolio"},
	}, func(ctx context.Context, in *changeInput) (*ChangeOutput, error) {
		v, err := d.Portfolio.Change(ctx, in.ID, in.From)
		if err != nil {
			return nil, problem(ctx, err)
		}
		return &ChangeOutput{Body: v}, nil
	})

	// POST because browsers cannot send a GET body. It saves nothing.
	huma.Register(api, huma.Operation{
		OperationID: "previewSnapshotAnalytics", Method: http.MethodPost, Path: "/api/v1/snapshots/{id}/analytics",
		Summary: "Analytics of one stored snapshot under temporary assumptions; saves nothing", Tags: []string{"portfolio"},
		DefaultStatus: http.StatusOK,
	}, func(ctx context.Context, in *assumeInput) (*PortfolioOutput, error) {
		v, err := d.Portfolio.Snapshot(ctx, in.ID, in.Body.Assumptions)
		return view(ctx, v, err)
	})

	huma.Register(api, huma.Operation{
		OperationID: "listClassifications", Method: http.MethodGet, Path: "/api/v1/classifications",
		Summary: "Saved manual classifications", Tags: []string{"classification"},
	}, func(ctx context.Context, _ *struct{}) (*ClassificationsOutput, error) {
		list, err := d.Portfolio.Classifications(ctx)
		if err != nil {
			return nil, problem(ctx, err)
		}
		out := &ClassificationsOutput{}
		out.Body.Classifications = list
		return out, nil
	})

	huma.Register(api, huma.Operation{
		OperationID: "putClassification", Method: http.MethodPut, Path: "/api/v1/classifications/{market}/{code}",
		Summary: "Classify a security by hand; stored snapshots do not change", Tags: []string{"classification"},
	}, func(ctx context.Context, in *putClassificationInput) (*ClassificationOutput, error) {
		c, err := d.Portfolio.Classify(ctx, domain.AssignedClassification{
			Market: domain.Market(in.Market), Code: in.Code, AssetClass: in.Body.AssetClass, FxExposure: in.Body.FxExposure,
		})
		if err != nil {
			return nil, problem(ctx, err)
		}
		return &ClassificationOutput{Body: c}, nil
	})

	huma.Register(api, huma.Operation{
		OperationID: "deleteClassification", Method: http.MethodDelete, Path: "/api/v1/classifications/{market}/{code}",
		Summary: "Remove a manual classification so the rules decide again", Tags: []string{"classification"},
	}, func(ctx context.Context, in *classificationKey) (*struct{}, error) {
		if err := d.Portfolio.Unclassify(ctx, domain.Market(in.Market), in.Code); err != nil {
			return nil, problem(ctx, err)
		}
		return nil, nil
	})

	huma.Register(api, huma.Operation{
		OperationID: "putUnderlying", Method: http.MethodPut, Path: "/api/v1/underlyings/{market}/{code}",
		Summary: "Say what a security follows; stored snapshots do not change", Tags: []string{"classification"},
	}, func(ctx context.Context, in *putUnderlyingInput) (*UnderlyingOutput, error) {
		u, err := d.Portfolio.Follow(ctx, domain.AssignedUnderlying{Market: domain.Market(in.Market), Code: in.Code, Underlying: in.Body.Underlying})
		if err != nil {
			return nil, problem(ctx, err)
		}
		return &UnderlyingOutput{Body: u}, nil
	})

	huma.Register(api, huma.Operation{
		OperationID: "deleteUnderlying", Method: http.MethodDelete, Path: "/api/v1/underlyings/{market}/{code}",
		Summary: "Remove a saved choice so the rules decide what the security follows", Tags: []string{"classification"},
	}, func(ctx context.Context, in *classificationKey) (*struct{}, error) {
		if err := d.Portfolio.Unfollow(ctx, domain.Market(in.Market), in.Code); err != nil {
			return nil, problem(ctx, err)
		}
		return nil, nil
	})

	// The underlying travels in the body and query: ids such as US:RGTI hold a colon.
	huma.Register(api, huma.Operation{
		OperationID: "putConcentrationLimit", Method: http.MethodPut, Path: "/api/v1/concentration-limits",
		Summary: "Set the user's limit on an underlying's exposure", Tags: []string{"portfolio"},
	}, func(ctx context.Context, in *putLimitInput) (*struct{}, error) {
		v, err := decimal.NewFromString(in.Body.MaxPct)
		if err != nil {
			return nil, huma.Error422UnprocessableEntity("한도는 숫자여야 합니다")
		}
		if err := d.Portfolio.SetConcentrationLimit(ctx, in.Body.Underlying, v); err != nil {
			return nil, problem(ctx, err)
		}
		return nil, nil
	})

	huma.Register(api, huma.Operation{
		OperationID: "deleteConcentrationLimit", Method: http.MethodDelete, Path: "/api/v1/concentration-limits",
		Summary: "Remove a limit", Tags: []string{"portfolio"},
	}, func(ctx context.Context, in *deleteLimitInput) (*struct{}, error) {
		if err := d.Portfolio.RemoveConcentrationLimit(ctx, in.Underlying); err != nil {
			return nil, problem(ctx, err)
		}
		return nil, nil
	})
}
