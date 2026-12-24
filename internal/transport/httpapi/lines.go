package httpapi

import (
	"context"
	"net/http"

	"github.com/danielgtaylor/huma/v2"
	"github.com/shopspring/decimal"

	"github.com/1ncarnati0n/PBai_backEnd/internal/domain"
)

type LinePointBody struct {
	Date  string          `json:"date" format:"date" doc:"A trading date on the chart; a horizontal line keeps where it was drawn"`
	Price decimal.Decimal `json:"price"`
}

type ChartLineBody struct {
	ID     string          `json:"id"`
	Kind   domain.LineKind `json:"kind" enum:"horizontal,trend"`
	Points []LinePointBody `json:"points" doc:"One for a horizontal line, two for a trend line, earlier first. Prices follow later splits"`
}

type LinesOutput struct {
	Body struct {
		Lines []ChartLineBody `json:"lines" doc:"In the order they were drawn"`
	}
}

type LineInput struct {
	Body struct {
		BarSetID string          `json:"barSetId" maxLength:"64" doc:"The bars it was drawn on"`
		Kind     domain.LineKind `json:"kind" enum:"horizontal,trend"`
		Points   []LinePointBody `json:"points" minItems:"1" maxItems:"2"`
	}
}

type LineIDInput struct {
	SymbolInput
	ID string `path:"id" maxLength:"64" doc:"Line id"`
}

type addLineInput struct {
	SymbolInput
	LineInput
}

type moveLineInput struct {
	LineIDInput
	LineInput
}

func registerLines(api huma.API, d Deps) {
	// Every call answers with the whole list, so a client never has to merge.
	list := func(ctx context.Context, s SymbolInput, err error) (*LinesOutput, error) {
		if err != nil {
			return nil, problem(ctx, err)
		}
		lines, err := d.Lines.List(ctx, domain.Market(s.Market), s.Code)
		if err != nil {
			return nil, problem(ctx, err)
		}
		out := &LinesOutput{}
		out.Body.Lines = make([]ChartLineBody, len(lines))
		for i, l := range lines {
			body := ChartLineBody{ID: l.ID, Kind: l.Kind, Points: make([]LinePointBody, len(l.Points))}
			for j, p := range l.Points {
				body.Points[j] = LinePointBody(p)
			}
			out.Body.Lines[i] = body
		}
		return out, nil
	}
	save := func(ctx context.Context, s SymbolInput, id string, in LineInput) (*LinesOutput, error) {
		points := make([]domain.LinePoint, len(in.Body.Points))
		for i, p := range in.Body.Points {
			points[i] = domain.LinePoint(p)
		}
		return list(ctx, s, d.Lines.Save(ctx, domain.Market(s.Market), s.Code, id, in.Body.BarSetID, in.Body.Kind, points))
	}
	const path = "/api/v1/charts/{market}/{code}/lines"

	huma.Register(api, huma.Operation{
		OperationID: "listChartLines", Method: http.MethodGet, Path: path,
		Summary: "The lines the user drew on a security's chart, on the price scale of its newest bars", Tags: []string{"chart"},
	}, func(ctx context.Context, in *SymbolInput) (*LinesOutput, error) {
		return list(ctx, *in, nil)
	})

	huma.Register(api, huma.Operation{
		OperationID: "addChartLine", Method: http.MethodPost, Path: path,
		Summary: "Draw a line; it goes last in the list", Tags: []string{"chart"}, DefaultStatus: http.StatusCreated,
	}, func(ctx context.Context, in *addLineInput) (*LinesOutput, error) {
		return save(ctx, in.SymbolInput, "", in.LineInput)
	})

	huma.Register(api, huma.Operation{
		OperationID: "moveChartLine", Method: http.MethodPut, Path: path + "/{id}",
		Summary: "Move a line; its kind stays", Tags: []string{"chart"},
	}, func(ctx context.Context, in *moveLineInput) (*LinesOutput, error) {
		return save(ctx, in.SymbolInput, in.ID, in.LineInput)
	})

	huma.Register(api, huma.Operation{
		OperationID: "deleteChartLine", Method: http.MethodDelete, Path: path + "/{id}",
		Summary: "Delete a line", Tags: []string{"chart"},
	}, func(ctx context.Context, in *LineIDInput) (*LinesOutput, error) {
		return list(ctx, in.SymbolInput, d.Lines.Delete(ctx, domain.Market(in.Market), in.Code, in.ID))
	})
}
