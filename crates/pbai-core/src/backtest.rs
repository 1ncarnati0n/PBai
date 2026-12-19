use std::collections::{BTreeMap, BTreeSet};

use rust_decimal::prelude::ToPrimitive;
use rust_decimal::Decimal;
use serde::{Deserialize, Serialize};

use crate::domain::{DataSource, FxSource};
use crate::quant::{dec0, dec2, normalize_daily_closes};
use crate::technicals::OhlcBar;

const TRADING_DAYS_PER_YEAR: f64 = 252.0;

/// Rebalancing trigger schedule for historical backtesting.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum RebalanceSchedule {
    BuyAndHold,
    Monthly,
    Quarterly,
    ThresholdPct(Decimal),
}

impl RebalanceSchedule {
    pub fn label_ko(&self) -> String {
        match self {
            RebalanceSchedule::BuyAndHold => "단순 보유 (Buy & Hold)".to_string(),
            RebalanceSchedule::Monthly => "월간 리밸런싱 (21거래일)".to_string(),
            RebalanceSchedule::Quarterly => "분기 리밸런싱 (63거래일)".to_string(),
            RebalanceSchedule::ThresholdPct(pct) => format!("괴리율 임계치 (±{}%p)", pct),
        }
    }
}

/// Parameters controlling a deterministic multi-asset historical backtest.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct BacktestConfig {
    pub initial_capital_krw: Decimal,
    pub monthly_contribution_krw: Decimal,
    pub target_weights_pct: BTreeMap<String, Decimal>,
    pub schedule: RebalanceSchedule,
    pub fee_bps: Decimal,
    pub risk_free_rate_pct: Decimal,
}

/// Single trading day point on the simulated equity & drawdown curve.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct EquityPoint {
    pub date: String,
    pub equity_krw: Decimal,
    pub drawdown_pct: Decimal,
    pub rebalanced: bool,
}

/// Complete Backtest Tear Sheet output.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct BacktestResult {
    pub schedule: RebalanceSchedule,
    pub start_date: String,
    pub end_date: String,
    pub trading_days: usize,
    pub initial_capital_krw: Decimal,
    pub total_contributed_krw: Decimal,
    pub final_equity_krw: Decimal,
    pub total_return_pct: Decimal,
    pub cagr_pct: Decimal,
    pub annualized_volatility_pct: Decimal,
    pub sharpe_ratio: Decimal,
    pub sortino_ratio: Decimal,
    pub calmar_ratio: Decimal,
    pub max_drawdown_pct: Decimal,
    pub rebalance_count: usize,
    pub total_fees_krw: Decimal,
    pub turnover_pct: Decimal,
    pub equity_curve: Vec<EquityPoint>,
    /// Provider whose holdings set the target weights. `None` until the caller stamps it, and for
    /// runs stored before this field existed.
    #[serde(default)]
    pub source: Option<DataSource>,
    /// Source of the USD/KRW rate used to turn holdings into target weights. Always written for
    /// new runs; stored runs from before this field read as `Unknown`.
    #[serde(default)]
    pub fx_source: FxSource,
}

impl BacktestResult {
    /// Records which provider and which kind of FX rate produced the target weights.
    pub fn with_provenance(mut self, source: DataSource, fx_source: FxSource) -> Self {
        self.source = Some(source);
        self.fx_source = fx_source;
        self
    }

    /// Why this run may not be saved, or `None` when it may: it needs a provider and a fetched
    /// rate, the same rule as rebalance plans.
    pub fn save_blocker(&self) -> Option<String> {
        if self.source.is_none() {
            return Some("출처(LIVE/MOCK)가 기록되지 않은 백테스트는 저장하지 않습니다".to_string());
        }
        if !self.fx_source.is_fetched() {
            return Some(format!(
                "USD/KRW 환율이 {}인 백테스트는 저장하지 않습니다",
                self.fx_source.label_ko()
            ));
        }
        None
    }

    /// True when a stored run may go into an AI prompt for a question about `source`. Runs of
    /// another provider, runs without a recorded provider ("이전 기록") and runs built on an
    /// estimated rate are left out.
    pub fn usable_as_input_for(&self, source: DataSource) -> bool {
        self.source == Some(source) && self.fx_source.is_fetched()
    }
}

/// Runs a deterministic multi-asset backtest over intersecting daily close series of target assets.
/// Returns `None` if fewer than 2 common trading dates exist or target weights sum to zero.
pub fn run_backtest(
    config: &BacktestConfig,
    candles_by_symbol: &BTreeMap<String, Vec<OhlcBar>>,
) -> Option<BacktestResult> {
    let initial_cap = config.initial_capital_krw.to_f64()?;
    if !initial_cap.is_finite() || initial_cap <= 0.0 {
        return None;
    }

    let mut positive_targets: Vec<(String, f64, BTreeMap<String, f64>)> = Vec::new();
    let mut weight_sum = 0.0_f64;

    for (sym, &w_dec) in &config.target_weights_pct {
        let w = w_dec.to_f64().unwrap_or(0.0);
        if w <= 0.0 || !w.is_finite() {
            continue;
        }
        let Some(bars) = candles_by_symbol.get(sym) else {
            continue;
        };
        let norm = normalize_daily_closes(bars);
        if norm.len() < 2 {
            continue;
        }
        let map: BTreeMap<String, f64> = norm.into_iter().collect();
        weight_sum += w;
        positive_targets.push((sym.clone(), w, map));
    }

    if positive_targets.is_empty() || weight_sum <= 0.0 {
        return None;
    }

    // Intersect dates across all included symbols
    let mut common_dates: BTreeSet<String> = positive_targets[0].2.keys().cloned().collect();
    for (_, _, map) in positive_targets.iter().skip(1) {
        common_dates.retain(|d| map.contains_key(d));
    }
    let dates: Vec<String> = common_dates.into_iter().collect();
    if dates.len() < 2 {
        return None;
    }

    let n_assets = positive_targets.len();
    let targets: Vec<f64> = positive_targets
        .iter()
        .map(|(_, w, _)| *w / weight_sum)
        .collect();
    let price_matrix: Vec<Vec<f64>> = dates
        .iter()
        .map(|d| {
            positive_targets
                .iter()
                .map(|(_, _, map)| map[d])
                .collect()
        })
        .collect();

    let fee_rate = (config.fee_bps.to_f64().unwrap_or(0.0).max(0.0)) / 10_000.0;
    let dca_amt = config.monthly_contribution_krw.to_f64().unwrap_or(0.0).max(0.0);
    let rf_annual = (config.risk_free_rate_pct.to_f64().unwrap_or(3.5)) / 100.0;

    // Day 0 initial allocation
    let mut shares: Vec<f64> = (0..n_assets)
        .map(|i| (initial_cap * targets[i]) / price_matrix[0][i])
        .collect();
    let mut total_contributed = initial_cap;
    let mut total_fees = 0.0_f64;
    let mut total_turnover_krw = 0.0_f64;
    let mut rebalance_count = 0usize;

    let mut peak_equity = initial_cap;
    let mut max_drawdown = 0.0_f64;
    let mut daily_returns = Vec::with_capacity(dates.len().saturating_sub(1));
    let mut equity_curve = Vec::with_capacity(dates.len());

    equity_curve.push(EquityPoint {
        date: dates[0].clone(),
        equity_krw: dec0(initial_cap),
        drawdown_pct: Decimal::ZERO,
        rebalanced: false,
    });

    let mut prev_equity = initial_cap;

    for t in 1..dates.len() {
        let mut values: Vec<f64> = (0..n_assets)
            .map(|i| shares[i] * price_matrix[t][i])
            .collect();
        let mut equity: f64 = values.iter().sum();

        // Time-weighted daily return before any DCA cash inflow
        let pre_dca_ret = if prev_equity > 0.0 {
            equity / prev_equity - 1.0
        } else {
            0.0
        };
        daily_returns.push(pre_dca_ret);

        // Monthly DCA contribution every 21 trading days
        if dca_amt > 0.0 && t % 21 == 0 {
            total_contributed += dca_amt;
            for i in 0..n_assets {
                let add_val = dca_amt * targets[i];
                shares[i] += add_val / price_matrix[t][i];
                values[i] += add_val;
            }
            equity += dca_amt;
        }

        let trigger = match config.schedule {
            RebalanceSchedule::BuyAndHold => false,
            RebalanceSchedule::Monthly => t % 21 == 0,
            RebalanceSchedule::Quarterly => t % 63 == 0,
            RebalanceSchedule::ThresholdPct(th_dec) => {
                let th = th_dec.to_f64().unwrap_or(5.0) / 100.0;
                if equity > 0.0 {
                    (0..n_assets)
                        .map(|i| ((values[i] / equity) - targets[i]).abs())
                        .fold(0.0_f64, f64::max)
                        >= th
                } else {
                    false
                }
            }
        };

        let mut rebalanced = false;
        if trigger && equity > 0.0 {
            let one_way_turnover: f64 = (0..n_assets)
                .map(|i| ((equity * targets[i]) - values[i]).abs())
                .sum::<f64>()
                * 0.5;
            if one_way_turnover > 1.0 {
                let fee = one_way_turnover * fee_rate;
                let net_equity = (equity - fee).max(0.0);
                for i in 0..n_assets {
                    shares[i] = (net_equity * targets[i]) / price_matrix[t][i];
                }
                equity = net_equity;
                total_fees += fee;
                total_turnover_krw += one_way_turnover;
                rebalance_count += 1;
                rebalanced = true;
            }
        }

        // Peak & drawdown tracking on time-weighted curve (or equity)
        if equity > peak_equity {
            peak_equity = equity;
        }
        let dd = if peak_equity > 0.0 {
            equity / peak_equity - 1.0
        } else {
            0.0
        };
        if dd < max_drawdown {
            max_drawdown = dd;
        }

        equity_curve.push(EquityPoint {
            date: dates[t].clone(),
            equity_krw: dec0(equity),
            drawdown_pct: dec2(dd * 100.0),
            rebalanced,
        });
        prev_equity = equity;
    }

    let final_equity = prev_equity;
    let trading_days = daily_returns.len();

    // Time-weighted cumulative growth factor from daily returns
    let tw_cum_factor: f64 = daily_returns.iter().fold(1.0_f64, |acc, &r| acc * (1.0 + r));
    let total_return_pct = if total_contributed > 0.0 && dca_amt == 0.0 {
        (final_equity / total_contributed - 1.0) * 100.0
    } else {
        (tw_cum_factor - 1.0) * 100.0
    };

    let years = (trading_days as f64) / TRADING_DAYS_PER_YEAR;
    let cagr = if years > 0.0 && tw_cum_factor > 0.0 {
        tw_cum_factor.powf(1.0 / years) - 1.0
    } else {
        0.0
    };

    let n = daily_returns.len();
    let mean = if n > 0 {
        daily_returns.iter().sum::<f64>() / (n as f64)
    } else {
        0.0
    };
    let ann_vol = if n >= 2 {
        let var = daily_returns
            .iter()
            .map(|r| {
                let d = r - mean;
                d * d
            })
            .sum::<f64>()
            / ((n - 1) as f64);
        var.sqrt() * TRADING_DAYS_PER_YEAR.sqrt()
    } else {
        0.0
    };

    let sharpe = if ann_vol > 1e-12 {
        (cagr - rf_annual) / ann_vol
    } else {
        0.0
    };

    let downside_sq: f64 = daily_returns
        .iter()
        .map(|&r| {
            let neg = r.min(0.0);
            neg * neg
        })
        .sum();
    let downside_dev = if n >= 2 {
        (downside_sq / ((n - 1) as f64)).sqrt() * TRADING_DAYS_PER_YEAR.sqrt()
    } else {
        0.0
    };
    let sortino = if downside_dev > 1e-12 {
        (cagr - rf_annual) / downside_dev
    } else {
        0.0
    };

    let calmar = if max_drawdown.abs() > 1e-9 {
        cagr / max_drawdown.abs()
    } else {
        0.0
    };

    let avg_equity = if !equity_curve.is_empty() {
        equity_curve
            .iter()
            .filter_map(|p| p.equity_krw.to_f64())
            .sum::<f64>()
            / (equity_curve.len() as f64)
    } else {
        initial_cap
    };
    let turnover_pct = if avg_equity > 0.0 {
        (total_turnover_krw / avg_equity) * 100.0
    } else {
        0.0
    };

    Some(BacktestResult {
        schedule: config.schedule,
        start_date: dates.first()?.clone(),
        end_date: dates.last()?.clone(),
        trading_days,
        initial_capital_krw: dec0(initial_cap),
        total_contributed_krw: dec0(total_contributed),
        final_equity_krw: dec0(final_equity),
        total_return_pct: dec2(total_return_pct),
        cagr_pct: dec2(cagr * 100.0),
        annualized_volatility_pct: dec2(ann_vol * 100.0),
        sharpe_ratio: dec2(sharpe),
        sortino_ratio: dec2(sortino),
        calmar_ratio: dec2(calmar),
        max_drawdown_pct: dec2(max_drawdown * 100.0),
        rebalance_count,
        total_fees_krw: dec0(total_fees),
        turnover_pct: dec2(turnover_pct),
        equity_curve,
        source: None,
        fx_source: FxSource::Unknown,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use rust_decimal::dec;

    fn bar(day_idx: usize, close: f64) -> OhlcBar {
        let month = (day_idx / 28) + 1;
        let day = (day_idx % 28) + 1;
        let c = Decimal::from_f64_retain(close).unwrap().round_dp(4);
        OhlcBar {
            timestamp: format!("2026-{month:02}-{day:02}T00:00:00Z"),
            open: c,
            high: c,
            low: c,
            close: c,
            volume: dec!(1000),
        }
    }

    fn diverging_candles() -> BTreeMap<String, Vec<OhlcBar>> {
        let mut pa = 100.0_f64;
        let mut pb = 100.0_f64;
        let mut a = Vec::new();
        let mut b = Vec::new();
        for i in 0..70 {
            if i > 0 {
                // Oscillating and diverging prices so weights drift past 5%
                pa *= if i < 35 { 1.015 } else { 0.990 };
                pb *= if i < 35 { 0.992 } else { 1.018 };
            }
            a.push(bar(i, pa));
            b.push(bar(i, pb));
        }
        let mut map = BTreeMap::new();
        map.insert("AAA".to_string(), a);
        map.insert("BBB".to_string(), b);
        map
    }

    #[test]
    fn buy_and_hold_never_rebalances_while_monthly_and_threshold_do() {
        let candles = diverging_candles();
        let mut weights = BTreeMap::new();
        weights.insert("AAA".to_string(), dec!(50));
        weights.insert("BBB".to_string(), dec!(50));

        let bnh = run_backtest(
            &BacktestConfig {
                initial_capital_krw: dec!(10_000_000),
                monthly_contribution_krw: Decimal::ZERO,
                target_weights_pct: weights.clone(),
                schedule: RebalanceSchedule::BuyAndHold,
                fee_bps: dec!(10),
                risk_free_rate_pct: dec!(3.5),
            },
            &candles,
        )
        .expect("bnh");
        assert_eq!(bnh.rebalance_count, 0);
        assert_eq!(bnh.total_fees_krw, Decimal::ZERO);

        let monthly = run_backtest(
            &BacktestConfig {
                initial_capital_krw: dec!(10_000_000),
                monthly_contribution_krw: Decimal::ZERO,
                target_weights_pct: weights.clone(),
                schedule: RebalanceSchedule::Monthly,
                fee_bps: dec!(10),
                risk_free_rate_pct: dec!(3.5),
            },
            &candles,
        )
        .expect("monthly");
        assert!(monthly.rebalance_count >= 2);
        assert!(monthly.total_fees_krw > Decimal::ZERO);
        assert!(monthly.turnover_pct > Decimal::ZERO);

        let thresh = run_backtest(
            &BacktestConfig {
                initial_capital_krw: dec!(10_000_000),
                monthly_contribution_krw: Decimal::ZERO,
                target_weights_pct: weights,
                schedule: RebalanceSchedule::ThresholdPct(dec!(5)),
                fee_bps: dec!(10),
                risk_free_rate_pct: dec!(3.5),
            },
            &candles,
        )
        .expect("thresh");
        assert!(thresh.rebalance_count >= 1);
    }

    #[test]
    fn dca_adds_contributions_and_keeps_time_weighted_returns_sane() {
        // Flat assets: 0% return, +1M monthly DCA over 50 trading days (2 DCA days: 21, 42)
        let mut bars_a = Vec::new();
        let mut bars_b = Vec::new();
        for i in 0..50 {
            bars_a.push(bar(i, 100.0));
            bars_b.push(bar(i, 100.0));
        }
        let mut candles = BTreeMap::new();
        candles.insert("AAA".to_string(), bars_a);
        candles.insert("BBB".to_string(), bars_b);

        let mut weights = BTreeMap::new();
        weights.insert("AAA".to_string(), dec!(50));
        weights.insert("BBB".to_string(), dec!(50));

        let res = run_backtest(
            &BacktestConfig {
                initial_capital_krw: dec!(10_000_000),
                monthly_contribution_krw: dec!(1_000_000),
                target_weights_pct: weights,
                schedule: RebalanceSchedule::Monthly,
                fee_bps: Decimal::ZERO,
                risk_free_rate_pct: dec!(3.5),
            },
            &candles,
        )
        .expect("dca backtest");

        assert_eq!(res.total_contributed_krw, dec!(12_000_000));
        assert_eq!(res.final_equity_krw, dec!(12_000_000));
        // Because cash inflows are excluded from daily return, flat prices give 0% TWR!
        assert_eq!(res.total_return_pct, Decimal::ZERO);
        assert_eq!(res.annualized_volatility_pct, Decimal::ZERO);
    }
}
