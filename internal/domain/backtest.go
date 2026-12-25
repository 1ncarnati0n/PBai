package domain

import (
	"time"

	"github.com/shopspring/decimal"
)

// HistoryKey names one downloaded series of long market history.
type HistoryKey string

const (
	HistoryUSExcess   HistoryKey = "us_excess"   // US stocks over the one-month bill, percent a day, dividends included
	HistoryExUSExcess HistoryKey = "exus_excess" // developed markets but the US, the same way, in dollars
	HistoryBill       HistoryKey = "us_bill"     // one-month Treasury bill, percent a month; dated the first of the month
	HistoryUS10Y      HistoryKey = "us_10y"      // ten-year Treasury yield, percent a year
	HistoryUSDKRW     HistoryKey = "usdkrw"      // won per dollar
)

var HistoryKeys = []HistoryKey{HistoryUSExcess, HistoryExUSExcess, HistoryBill, HistoryUS10Y, HistoryUSDKRW}

type HistoryPoint struct {
	Date  string // 2006-01-02
	Value float64
}

// HistorySet is one download of a series, as published. It is immutable: a
// publisher may revise the past, and an old backtest must still say what it read.
type HistorySet struct {
	ID         string
	Key        HistoryKey
	Provider   string // public or mock
	Source     string // whom to cite
	CapturedAt time.Time
	Points     []HistoryPoint
}

// BacktestAsset is something a backtest can hold.
type BacktestAsset string

const (
	USStock   BacktestAsset = "us_stock"
	ExUSStock BacktestAsset = "exus_stock"
	USBond    BacktestAsset = "us_bond"
	USBill    BacktestAsset = "us_bill"
)

var BacktestAssets = []BacktestAsset{USStock, ExUSStock, USBond, USBill}

type BacktestWeight struct {
	Asset BacktestAsset   `json:"asset" enum:"us_stock,exus_stock,us_bond,us_bill"`
	Pct   decimal.Decimal `json:"pct"`
}

// BacktestSpec is everything that decides a backtest's result, besides the data.
type BacktestSpec struct {
	Weights          []BacktestWeight `json:"weights" minItems:"1" maxItems:"4" doc:"Adds up to 100"`
	Rebalance        string           `json:"rebalance" enum:"none,monthly,yearly" doc:"When weights are brought back"`
	TrendMonths      int              `json:"trendMonths" minimum:"0" maximum:"24" doc:"At each month's end, hold bills instead of any asset at or below its average over this many month ends; 0 is off"`
	From             string           `json:"from" doc:"First month, 2006-01; empty for the earliest the data allows"`
	To               string           `json:"to" doc:"Last month; empty for the latest"`
	Currency         Currency         `json:"currency" enum:"KRW,USD" doc:"What results are measured in"`
	StartKRW         decimal.Decimal  `json:"startKrw" doc:"Money at the start; decides how much the yearly deduction is worth"`
	CostPct          decimal.Decimal  `json:"costPct" doc:"Of each amount bought or sold"`
	GainsTaxPct      decimal.Decimal  `json:"gainsTaxPct" doc:"On a year's net realised gains over the deduction"`
	DeductionKRW     decimal.Decimal  `json:"deductionKrw" doc:"Yearly; not applied when measured in dollars"`
	IncomeTaxPct     decimal.Decimal  `json:"incomeTaxPct" doc:"On dividends and interest"`
	DividendYieldPct decimal.Decimal  `json:"dividendYieldPct" doc:"Assumed part of the stock return paid as dividends each year; the data does not say"`
}

// Backtest is one attempt. Every attempt is kept: how many were made is part of what a result means.
type Backtest struct {
	ID        string
	CreatedAt time.Time
	Engine    int    // version of the calculation
	Spec      string // JSON of the BacktestSpec, normalised: equal attempts have equal text
	Sets      []string
	Result    string // JSON
}
