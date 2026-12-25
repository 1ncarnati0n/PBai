// Package public downloads long market history that needs no account and may be
// stored: Kenneth French's data library and the Federal Reserve Board's own
// releases (docs/research/backtest-data.md). FRED has the same Fed series but
// its terms forbid keeping them in a database.
package public

import (
	"archive/zip"
	"bytes"
	"context"
	"encoding/csv"
	"fmt"
	"html"
	"io"
	"net/http"
	"regexp"
	"strconv"
	"strings"
	"time"

	"github.com/1ncarnati0n/PBai_backEnd/internal/domain"
	"github.com/1ncarnati0n/PBai_backEnd/internal/marketdata"
)

const (
	frenchURL = "https://mba.tuck.dartmouth.edu/pages/faculty/ken.french/ftp/"
	fedURL    = "https://www.federalreserve.gov/"
	french    = "Kenneth R. French Data Library (Copyright Eugene F. Fama and Kenneth R. French)"
	fed       = "Board of Governors of the Federal Reserve System"
	maxBody   = 16 << 20

	yields = "datadownload/Output.aspx?rel=H15&series=bf17364827e38702b42a58cf8eaa3f78&lastobs=&from=&to=&filetype=csv&label=include&layout=seriescolumn"
	tenY   = "RIFLGFCY10_N.B"
)

// The won by decade: each page overlaps none of the others when cut at from.
var wonPages = []struct{ path, from, until string }{
	{"releases/h10/hist/dat89_ko.htm", "1981-01-01", "1990-01-01"},
	{"releases/h10/hist/dat96_ko.htm", "1990-01-01", "2000-01-01"},
	{"releases/h10/hist/dat00_ko.htm", "2000-01-01", "9999-01-01"},
}

type Provider struct {
	french, fed string
	http        *http.Client
}

func New() *Provider {
	return &Provider{french: frenchURL, fed: fedURL, http: &http.Client{Timeout: 60 * time.Second}}
}

func (p *Provider) History(ctx context.Context) ([]domain.HistorySet, error) {
	var out []domain.HistorySet
	for _, f := range []struct {
		key    domain.HistoryKey
		file   string
		digits int
		column string
	}{
		{domain.HistoryUSExcess, "F-F_Research_Data_Factors_daily_CSV.zip", 8, "Mkt-RF"},
		{domain.HistoryExUSExcess, "Developed_ex_US_3_Factors_Daily_CSV.zip", 8, "Mkt-RF"},
		{domain.HistoryBill, "F-F_Research_Data_Factors_CSV.zip", 6, "RF"},
	} {
		body, err := p.get(ctx, p.french+f.file)
		if err != nil {
			return nil, err
		}
		points, err := factors(body, f.digits, f.column)
		if err != nil {
			return nil, fmt.Errorf("%w: %s: %v", marketdata.ErrHistory, f.file, err)
		}
		out = append(out, domain.HistorySet{Key: f.key, Source: french, Points: points})
	}

	body, err := p.get(ctx, p.fed+yields)
	if err != nil {
		return nil, err
	}
	points, err := tenYear(body)
	if err != nil {
		return nil, fmt.Errorf("%w: H.15: %v", marketdata.ErrHistory, err)
	}
	out = append(out, domain.HistorySet{Key: domain.HistoryUS10Y, Source: fed + ", H.15", Points: points})

	won := domain.HistorySet{Key: domain.HistoryUSDKRW, Source: fed + ", H.10"}
	for _, page := range wonPages {
		body, err := p.get(ctx, p.fed+page.path)
		if err != nil {
			return nil, err
		}
		for _, x := range rates(body) {
			if x.Date >= page.from && x.Date < page.until {
				won.Points = append(won.Points, x)
			}
		}
	}
	out = append(out, won)
	for i := range out {
		out[i].Provider = "public"
		if err := marketdata.CheckHistory(out[i]); err != nil {
			return nil, err
		}
	}
	return out, nil
}

func (p *Provider) get(ctx context.Context, url string) ([]byte, error) {
	req, err := http.NewRequestWithContext(ctx, http.MethodGet, url, nil)
	if err != nil {
		return nil, err
	}
	res, err := p.http.Do(req)
	if err != nil {
		return nil, fmt.Errorf("%w: %v", marketdata.ErrHistory, err)
	}
	defer res.Body.Close()
	if res.StatusCode != http.StatusOK {
		return nil, fmt.Errorf("%w: %s answered %d", marketdata.ErrHistory, url, res.StatusCode)
	}
	return limited(res.Body)
}

func limited(r io.Reader) ([]byte, error) {
	b, err := io.ReadAll(io.LimitReader(r, maxBody+1))
	if err == nil && len(b) > maxBody {
		err = fmt.Errorf("larger than %d bytes", maxBody)
	}
	if err != nil {
		return nil, fmt.Errorf("%w: %v", marketdata.ErrHistory, err)
	}
	return b, nil
}

// factors reads one column of the first table whose dates have so many
// digits. A monthly file goes on with a yearly table; the first other row ends it.
func factors(zipped []byte, digits int, column string) ([]domain.HistoryPoint, error) {
	z, err := zip.NewReader(bytes.NewReader(zipped), int64(len(zipped)))
	if err != nil {
		return nil, err
	}
	if len(z.File) != 1 {
		return nil, fmt.Errorf("%d files", len(z.File))
	}
	f, err := z.File[0].Open()
	if err != nil {
		return nil, err
	}
	defer f.Close()
	text, err := limited(f)
	if err != nil {
		return nil, err
	}
	var out []domain.HistoryPoint
	at := -1
	for line := range strings.Lines(string(text)) {
		cells := strings.Split(line, ",")
		for i := range cells {
			cells[i] = strings.TrimSpace(cells[i])
		}
		if at < 0 {
			for i, c := range cells {
				if c == column {
					at = i
				}
			}
			continue
		}
		layout := "20060102"[:digits]
		day, err := time.Parse(layout, cells[0])
		if err != nil || len(cells) <= at {
			if len(out) > 0 {
				break
			}
			continue
		}
		v, err := strconv.ParseFloat(cells[at], 64)
		if err != nil {
			return nil, err
		}
		if v <= -99 {
			continue // their mark for a missing value
		}
		out = append(out, domain.HistoryPoint{Date: day.Format(time.DateOnly), Value: v})
	}
	return out, nil
}

func tenYear(body []byte) ([]domain.HistoryPoint, error) {
	r := csv.NewReader(bytes.NewReader(body))
	r.FieldsPerRecord = -1
	rows, err := r.ReadAll()
	if err != nil {
		return nil, err
	}
	var out []domain.HistoryPoint
	at := -1
	for _, row := range rows {
		if row[0] == "Time Period" {
			for i, c := range row {
				if c == tenY {
					at = i
				}
			}
			continue
		}
		if at < 0 || at >= len(row) || row[at] == "" || row[at] == "ND" {
			continue
		}
		v, err := strconv.ParseFloat(row[at], 64)
		if err != nil {
			return nil, err
		}
		out = append(out, domain.HistoryPoint{Date: row[0], Value: v})
	}
	return out, nil
}

var (
	tag  = regexp.MustCompile(`<[^>]*>`)
	rate = regexp.MustCompile(`(\d{1,2})-([A-Za-z]{3})-\s*(\d{2})\s+(\d+\.\d+)`) // "ND" days do not match
)

func rates(page []byte) []domain.HistoryPoint {
	text := strings.ReplaceAll(html.UnescapeString(tag.ReplaceAllString(string(page), "")), "\u00a0", " ")
	var out []domain.HistoryPoint
	for _, m := range rate.FindAllStringSubmatch(text, -1) {
		// Go reads 69..99 as the 1900s and the rest as the 2000s.
		day, err := time.Parse("2-Jan-06", m[1]+"-"+strings.ToUpper(m[2][:1])+strings.ToLower(m[2][1:])+"-"+m[3])
		if err != nil {
			continue
		}
		v, err := strconv.ParseFloat(m[4], 64)
		if err != nil {
			continue
		}
		out = append(out, domain.HistoryPoint{Date: day.Format(time.DateOnly), Value: v})
	}
	return out
}
