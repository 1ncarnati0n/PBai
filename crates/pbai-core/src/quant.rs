use std::collections::{BTreeMap, BTreeSet};

use rust_decimal::prelude::ToPrimitive;
use rust_decimal::{dec, Decimal};
use serde::{Deserialize, Serialize};

use crate::analytics::PortfolioAnalytics;
use crate::technicals::OhlcBar;

const TRADING_DAYS_PER_YEAR: f64 = 252.0;

/// Per-asset quantitative risk and return metrics computed from daily OHLCV closes.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AssetRiskMetric {
    pub symbol: String,
    pub name: String,
    pub weight_pct: Decimal,
    pub bars_used: usize,
    pub annualized_return_pct: Decimal,
    pub annualized_volatility_pct: Decimal,
    pub sharpe_ratio: Decimal,
    pub sortino_ratio: Decimal,
    pub max_drawdown_pct: Decimal,
    /// Historical 1-day 95% VaR loss magnitude (%).
    pub var_95_daily_pct: Decimal,
    /// Historical 1-day 95% CVaR / Expected Shortfall loss magnitude (%).
    pub cvar_95_daily_pct: Decimal,
}

/// Symmetric N x N pairwise return correlation matrix across holdings.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CorrelationMatrix {
    pub symbols: Vec<String>,
    pub matrix: Vec<Vec<Decimal>>,
    pub avg_pairwise_correlation: Decimal,
    pub highest_pair: Option<(String, String, Decimal)>,
    pub lowest_pair: Option<(String, String, Decimal)>,
}

/// Comprehensive portfolio-level quantitative risk, diversification, and correlation report.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PortfolioQuantReport {
    pub risk_free_rate_pct: Decimal,
    pub aligned_days: usize,
    pub annualized_return_pct: Decimal,
    pub annualized_volatility_pct: Decimal,
    pub sharpe_ratio: Decimal,
    pub sortino_ratio: Decimal,
    pub calmar_ratio: Decimal,
    pub max_drawdown_pct: Decimal,
    pub var_95_daily_pct: Decimal,
    pub cvar_95_daily_pct: Decimal,
    pub var_95_daily_krw: Decimal,
    pub cvar_95_daily_krw: Decimal,
    pub diversification_ratio: Decimal,
    pub herfindahl_hhi: Decimal,
    pub effective_num_positions: Decimal,
    pub assets: Vec<AssetRiskMetric>,
    pub correlation: CorrelationMatrix,
    pub warnings: Vec<String>,
}

/// Normalizes bars by date prefix (`YYYY-MM-DD`), sorts oldest-first, deduplicates,
/// and filters out non-positive close prices.
pub(crate) fn normalize_daily_closes(bars: &[OhlcBar]) -> Vec<(String, f64)> {
    let mut by_date: BTreeMap<String, f64> = BTreeMap::new();
    for bar in bars {
        if let Some(close) = bar.close.to_f64() {
            if close.is_finite() && close > 0.0 {
                let date_len = bar.timestamp.len().min(10);
                let date_key = bar.timestamp[..date_len].to_string();
                by_date.insert(date_key, close);
            }
        }
    }
    by_date.into_iter().collect()
}

pub(crate) fn simple_returns_map(series: &[(String, f64)]) -> BTreeMap<String, f64> {
    let mut out = BTreeMap::new();
    for pair in series.windows(2) {
        let prev = pair[0].1;
        let curr = pair[1].1;
        if prev > 0.0 && curr.is_finite() {
            out.insert(pair[1].0.clone(), (curr - prev) / prev);
        }
    }
    out
}

pub(crate) fn dec2(v: f64) -> Decimal {
    if !v.is_finite() {
        return Decimal::ZERO;
    }
    Decimal::from_f64_retain(v)
        .map(|d| d.round_dp(2))
        .unwrap_or(Decimal::ZERO)
}

pub(crate) fn dec3(v: f64) -> Decimal {
    if !v.is_finite() {
        return Decimal::ZERO;
    }
    Decimal::from_f64_retain(v)
        .map(|d| d.round_dp(3))
        .unwrap_or(Decimal::ZERO)
}

pub(crate) fn dec0(v: f64) -> Decimal {
    if !v.is_finite() {
        return Decimal::ZERO;
    }
    Decimal::from_f64_retain(v)
        .map(|d| d.round_dp(0))
        .unwrap_or(Decimal::ZERO)
}

#[derive(Default)]
struct SeriesStats {
    ann_return: f64,
    ann_vol: f64,
    sharpe: f64,
    sortino: f64,
    mdd: f64,
    var_95: f64,
    cvar_95: f64,
}

fn compute_series_stats(returns: &[f64], rf_annual: f64) -> SeriesStats {
    let n = returns.len();
    if n == 0 {
        return SeriesStats::default();
    }

    // Compound growth & equity-curve drawdown from daily returns
    let mut equity = 1.0_f64;
    let mut peak = 1.0_f64;
    let mut max_dd = 0.0_f64;
    for &r in returns {
        equity *= (1.0 + r).max(1e-9);
        if equity > peak {
            peak = equity;
        }
        let dd = equity / peak - 1.0;
        if dd < max_dd {
            max_dd = dd;
        }
    }

    let ann_return = if n > 0 && equity > 0.0 {
        equity.powf(TRADING_DAYS_PER_YEAR / (n as f64)) - 1.0
    } else {
        0.0
    };

    let mean = returns.iter().sum::<f64>() / (n as f64);
    let ann_vol = if n >= 2 {
        let var = returns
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
        (ann_return - rf_annual) / ann_vol
    } else {
        0.0
    };

    // Downside semi-deviation relative to 0% daily return threshold across all N days
    let downside_sq_sum: f64 = returns
        .iter()
        .map(|&r| {
            let neg = r.min(0.0);
            neg * neg
        })
        .sum();
    let downside_dev = if n >= 2 {
        (downside_sq_sum / ((n - 1) as f64)).sqrt() * TRADING_DAYS_PER_YEAR.sqrt()
    } else {
        0.0
    };
    let sortino = if downside_dev > 1e-12 {
        (ann_return - rf_annual) / downside_dev
    } else {
        0.0
    };

    let mut sorted = returns.to_vec();
    sorted.sort_by(|a, b| a.total_cmp(b));
    let tail_count = ((n as f64) * 0.05).ceil().max(1.0) as usize;
    let tail_idx = tail_count.saturating_sub(1).min(n - 1);
    let var_95 = (-sorted[tail_idx]).max(0.0);
    let tail_mean = sorted[..tail_count].iter().sum::<f64>() / (tail_count as f64);
    let cvar_95 = (-tail_mean).max(0.0);

    SeriesStats {
        ann_return,
        ann_vol,
        sharpe,
        sortino,
        mdd: max_dd,
        var_95,
        cvar_95,
    }
}

fn pearson_corr(a: &[f64], b: &[f64]) -> Option<f64> {
    let n = a.len().min(b.len());
    if n < 2 {
        return None;
    }
    let mean_a = a[..n].iter().sum::<f64>() / (n as f64);
    let mean_b = b[..n].iter().sum::<f64>() / (n as f64);

    let mut cov = 0.0_f64;
    let mut var_a = 0.0_f64;
    let mut var_b = 0.0_f64;
    for i in 0..n {
        let da = a[i] - mean_a;
        let db = b[i] - mean_b;
        cov += da * db;
        var_a += da * da;
        var_b += db * db;
    }

    let denom = (var_a * var_b).sqrt();
    if denom <= 1e-15 {
        return None;
    }
    Some((cov / denom).clamp(-1.0, 1.0))
}

/// Computes deterministic portfolio-level risk metrics, HHI concentration, diversification ratio,
/// 95% historical VaR/CVaR, and pairwise return correlation matrix.
pub fn compute_portfolio_quant(
    analytics: &PortfolioAnalytics,
    candles_by_symbol: &BTreeMap<String, Vec<OhlcBar>>,
    risk_free_rate_pct: Decimal,
) -> PortfolioQuantReport {
    let rf_pct_f64 = risk_free_rate_pct.to_f64().unwrap_or(3.5);
    let rf_annual = rf_pct_f64 / 100.0;

    // 1. HHI & Effective Number of Positions across positive-value holdings
    let invested_sum_f64: f64 = analytics
        .holdings
        .iter()
        .filter_map(|h| h.evaluation_krw.to_f64())
        .filter(|v| *v > 0.0)
        .sum();

    let hhi_f64: f64 = if invested_sum_f64 > 0.0 {
        analytics
            .holdings
            .iter()
            .filter_map(|h| h.evaluation_krw.to_f64())
            .filter(|v| *v > 0.0)
            .map(|v| {
                let w_pct = (v / invested_sum_f64) * 100.0;
                w_pct * w_pct
            })
            .sum()
    } else {
        0.0
    };
    let effective_n_f64 = if hhi_f64 > 1e-9 {
        10_000.0 / hhi_f64
    } else {
        0.0
    };

    // 2. Per-asset return series and stats
    let mut assets = Vec::with_capacity(analytics.holdings.len());
    let mut symbol_returns: Vec<(String, f64, BTreeMap<String, f64>, f64)> = Vec::new();
    let mut all_dates: BTreeSet<String> = BTreeSet::new();

    for h in &analytics.holdings {
        let weight_norm = if invested_sum_f64 > 0.0 {
            h.evaluation_krw.to_f64().unwrap_or(0.0).max(0.0) / invested_sum_f64
        } else {
            0.0
        };

        let raw_bars = candles_by_symbol
            .get(&h.symbol)
            .map(|v| v.as_slice())
            .unwrap_or(&[]);
        let series = normalize_daily_closes(raw_bars);
        let ret_map = simple_returns_map(&series);
        for d in ret_map.keys() {
            all_dates.insert(d.clone());
        }

        let ret_vec: Vec<f64> = ret_map.values().copied().collect();
        let stats = compute_series_stats(&ret_vec, rf_annual);

        // Exact price-series peak-to-trough MDD (in case close sequence differs slightly)
        let price_mdd = if series.len() >= 2 {
            let mut peak = series[0].1;
            let mut mdd = 0.0_f64;
            for &(_, p) in &series {
                if p > peak {
                    peak = p;
                }
                let dd = p / peak - 1.0;
                if dd < mdd {
                    mdd = dd;
                }
            }
            mdd
        } else {
            stats.mdd
        };

        assets.push(AssetRiskMetric {
            symbol: h.symbol.clone(),
            name: h.name.clone(),
            weight_pct: h.portfolio_weight_pct,
            bars_used: series.len(),
            annualized_return_pct: dec2(stats.ann_return * 100.0),
            annualized_volatility_pct: dec2(stats.ann_vol * 100.0),
            sharpe_ratio: dec2(stats.sharpe),
            sortino_ratio: dec2(stats.sortino),
            max_drawdown_pct: dec2(price_mdd * 100.0),
            var_95_daily_pct: dec2(stats.var_95 * 100.0),
            cvar_95_daily_pct: dec2(stats.cvar_95 * 100.0),
        });

        if !ret_map.is_empty() {
            symbol_returns.push((h.symbol.clone(), weight_norm, ret_map, stats.ann_vol));
        }
    }

    // 3. Weighted portfolio daily return series across aligned dates
    let mut port_returns = Vec::new();
    for date in &all_dates {
        let mut active_weight_sum = 0.0_f64;
        let mut weighted_ret = 0.0_f64;
        for (_, w, rmap, _) in &symbol_returns {
            if let Some(&r) = rmap.get(date) {
                if *w > 0.0 {
                    active_weight_sum += *w;
                    weighted_ret += *w * r;
                }
            }
        }
        if active_weight_sum > 1e-12 {
            port_returns.push(weighted_ret / active_weight_sum);
        }
    }

    let aligned_days = port_returns.len();
    let p_stats = compute_series_stats(&port_returns, rf_annual);
    let calmar = if p_stats.mdd.abs() > 1e-9 {
        p_stats.ann_return / p_stats.mdd.abs()
    } else {
        0.0
    };

    let active_vol_weight_sum: f64 = symbol_returns
        .iter()
        .filter(|(_, w, ..)| *w > 0.0)
        .map(|(_, w, _, vol)| *w * *vol)
        .sum();
    let active_w_sum: f64 = symbol_returns
        .iter()
        .filter(|(_, w, ..)| *w > 0.0)
        .map(|(_, w, ..)| *w)
        .sum();
    let avg_weighted_vol = if active_w_sum > 1e-12 {
        active_vol_weight_sum / active_w_sum
    } else {
        0.0
    };
    let div_ratio = if p_stats.ann_vol > 1e-12 {
        avg_weighted_vol / p_stats.ann_vol
    } else if aligned_days > 0 {
        1.0
    } else {
        0.0
    };

    let total_krw_f64 = analytics.total_krw.to_f64().unwrap_or(0.0).max(0.0);
    let var_krw = total_krw_f64 * p_stats.var_95;
    let cvar_krw = total_krw_f64 * p_stats.cvar_95;

    // 4. Pairwise N x N Pearson correlation matrix
    let corr_symbols: Vec<String> = symbol_returns.iter().map(|(s, ..)| s.clone()).collect();
    let m = corr_symbols.len();
    let mut matrix = vec![vec![Decimal::ZERO; m]; m];
    let mut pair_sum = 0.0_f64;
    let mut pair_count = 0usize;
    let mut highest_pair: Option<(String, String, f64)> = None;
    let mut lowest_pair: Option<(String, String, f64)> = None;

    for i in 0..m {
        matrix[i][i] = dec!(1.000);
        for j in (i + 1)..m {
            let mut xs = Vec::new();
            let mut ys = Vec::new();
            for (d, &rx) in &symbol_returns[i].2 {
                if let Some(&ry) = symbol_returns[j].2.get(d) {
                    xs.push(rx);
                    ys.push(ry);
                }
            }
            let corr = pearson_corr(&xs, &ys).unwrap_or(0.0);
            let corr_dec = dec3(corr);
            matrix[i][j] = corr_dec;
            matrix[j][i] = corr_dec;

            if xs.len() >= 2 {
                pair_sum += corr;
                pair_count += 1;
                if highest_pair.as_ref().is_none_or(|(_, _, best)| corr > *best) {
                    highest_pair = Some((corr_symbols[i].clone(), corr_symbols[j].clone(), corr));
                }
                if lowest_pair.as_ref().is_none_or(|(_, _, low)| corr < *low) {
                    lowest_pair = Some((corr_symbols[i].clone(), corr_symbols[j].clone(), corr));
                }
            }
        }
    }

    let avg_corr = if pair_count > 0 {
        dec3(pair_sum / (pair_count as f64))
    } else {
        Decimal::ZERO
    };

    let correlation = CorrelationMatrix {
        symbols: corr_symbols,
        matrix,
        avg_pairwise_correlation: avg_corr,
        highest_pair: highest_pair.map(|(a, b, v)| (a, b, dec3(v))),
        lowest_pair: lowest_pair.map(|(a, b, v)| (a, b, dec3(v))),
    };

    // 5. Deterministic Korean risk warnings
    let mut warnings = Vec::new();
    if !analytics.data_quality.totals_complete {
        warnings.push(
            "현금 빠짐으로 총자산이 불완전합니다: 원화 VaR/CVaR 금액은 불완전 값입니다 (비율 지표는 보유 종목 수익률만 사용)."
                .to_string(),
        );
    }
    if analytics.data_quality.fx_estimated {
        warnings.push(format!(
            "USD/KRW 환율이 {}입니다: 원화 VaR/CVaR 금액과 달러 종목 비중은 추정 값입니다.",
            analytics.data_quality.fx_source.label_ko()
        ));
    }
    if let Some((a, b, c)) = &correlation.highest_pair {
        if *c >= dec!(0.85) {
            warnings.push(format!(
                "고상관 중복 위험: {} ↔ {} 일별 수익률 상관계수가 {}으로 매우 높습니다.",
                a, b, c
            ));
        }
    }
    if effective_n_f64 > 0.0 && effective_n_f64 < 4.0 {
        warnings.push(format!(
            "포지션 집중도 주의: 유효 분산 종목 수(10000/HHI)가 {:.2}개로 4개 미만입니다.",
            effective_n_f64
        ));
    }
    let mdd_pct = dec2(p_stats.mdd * 100.0);
    if aligned_days > 0 && mdd_pct <= dec!(-20.0) {
        warnings.push(format!(
            "과거 최대 낙폭 주의: 분석 기간 포트폴리오 MDD가 {}%로 -20%를 하회했습니다.",
            mdd_pct
        ));
    }
    if aligned_days == 0 {
        warnings.push("보유 종목의 일봉 데이터가 부족하여 포트폴리오 리스크 지표를 산출하지 못했습니다.".to_string());
    }

    PortfolioQuantReport {
        risk_free_rate_pct,
        aligned_days,
        annualized_return_pct: dec2(p_stats.ann_return * 100.0),
        annualized_volatility_pct: dec2(p_stats.ann_vol * 100.0),
        sharpe_ratio: dec2(p_stats.sharpe),
        sortino_ratio: dec2(p_stats.sortino),
        calmar_ratio: dec2(calmar),
        max_drawdown_pct: mdd_pct,
        var_95_daily_pct: dec2(p_stats.var_95 * 100.0),
        cvar_95_daily_pct: dec2(p_stats.cvar_95 * 100.0),
        var_95_daily_krw: dec0(var_krw),
        cvar_95_daily_krw: dec0(cvar_krw),
        diversification_ratio: dec2(div_ratio),
        herfindahl_hhi: dec0(hhi_f64),
        effective_num_positions: dec2(effective_n_f64),
        assets,
        correlation,
        warnings,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::analytics::compute_analytics;
    use crate::domain::{CashBalance, Currency, FxExposure, Holding, IpsPolicy, PortfolioSnapshot, Track};
    use chrono::Utc;
    use uuid::Uuid;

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

    fn two_asset_analytics() -> PortfolioAnalytics {
        let snap = PortfolioSnapshot::new(
            Uuid::new_v4(),
            Utc::now(),
            1,
            "111***222".to_string(),
            crate::domain::FxRate::fetched(dec!(1400)),
            vec![
                Holding {
                    symbol: "AAA".to_string(),
                    name: "Asset A".to_string(),
                    currency: Currency::Krw,
                    track: Track::KrwTrack,
                    asset_class: crate::domain::AssetClass::KrEquity,
                    fx_exposure: FxExposure::KrwPure,
                    quantity: dec!(100),
                    avg_purchase_price: dec!(10000),
                    last_price: dec!(10000),
                    evaluation_amount: dec!(1000000),
                    purchase_amount: dec!(1000000),
                    profit_loss: Decimal::ZERO,
                    profit_loss_rate: Decimal::ZERO,
                },
                Holding {
                    symbol: "BBB".to_string(),
                    name: "Asset B".to_string(),
                    currency: Currency::Krw,
                    track: Track::KrwTrack,
                    asset_class: crate::domain::AssetClass::KrListedGlobalEtf,
                    fx_exposure: FxExposure::KrwUnhedgedGlobal,
                    quantity: dec!(100),
                    avg_purchase_price: dec!(10000),
                    last_price: dec!(10000),
                    evaluation_amount: dec!(1000000),
                    purchase_amount: dec!(1000000),
                    profit_loss: Decimal::ZERO,
                    profit_loss_rate: Decimal::ZERO,
                },
            ],
            vec![
                CashBalance {
                    currency: Currency::Krw,
                    buying_power: dec!(500000),
                },
                CashBalance {
                    currency: Currency::Usd,
                    buying_power: Decimal::ZERO,
                },
            ],
        );
        compute_analytics(&snap, &IpsPolicy::default(), None)
    }

    #[test]
    fn identical_assets_produce_corr_one_and_high_corr_warning() {
        let analytics = two_asset_analytics();
        let mut p = 100.0_f64;
        let mut bars = Vec::new();
        for i in 0..45 {
            let r = if i % 2 == 0 { 0.012 } else { -0.007 };
            if i > 0 {
                p *= 1.0 + r;
            }
            bars.push(bar(i, p));
        }

        let mut map = BTreeMap::new();
        map.insert("AAA".to_string(), bars.clone());
        map.insert("BBB".to_string(), bars);

        let report = compute_portfolio_quant(&analytics, &map, dec!(3.5));
        assert_eq!(report.correlation.symbols, vec!["AAA", "BBB"]);
        assert_eq!(report.correlation.matrix[0][0], dec!(1.000));
        assert_eq!(report.correlation.matrix[0][1], dec!(1.000));
        assert!(report
            .warnings
            .iter()
            .any(|w| w.contains("고상관 중복 위험")));
    }

    #[test]
    fn negatively_correlated_assets_boost_diversification_ratio() {
        let analytics = two_asset_analytics();
        let mut pa = 100.0_f64;
        let mut pb = 100.0_f64;
        let mut bars_a = Vec::new();
        let mut bars_b = Vec::new();
        for i in 0..50 {
            let (ra, rb) = if i % 2 == 0 {
                (0.02, -0.015)
            } else {
                (-0.012, 0.022)
            };
            if i > 0 {
                pa *= 1.0 + ra;
                pb *= 1.0 + rb;
            }
            bars_a.push(bar(i, pa));
            bars_b.push(bar(i, pb));
        }

        let mut map = BTreeMap::new();
        map.insert("AAA".to_string(), bars_a);
        map.insert("BBB".to_string(), bars_b);

        let report = compute_portfolio_quant(&analytics, &map, dec!(3.5));
        assert!(report.correlation.matrix[0][1] < dec!(-0.500));
        assert!(report.diversification_ratio > Decimal::ONE);
        assert_eq!(report.herfindahl_hhi, dec!(5000));
        assert_eq!(report.effective_num_positions, dec!(2.00));
        assert!(report.var_95_daily_pct >= Decimal::ZERO);
        assert!(report.cvar_95_daily_pct >= report.var_95_daily_pct);
    }

    #[test]
    fn empty_candles_return_graceful_zero_report() {
        let analytics = two_asset_analytics();
        let map = BTreeMap::new();
        let report = compute_portfolio_quant(&analytics, &map, dec!(3.5));
        assert_eq!(report.aligned_days, 0);
        assert_eq!(report.annualized_volatility_pct, Decimal::ZERO);
        assert!(!report.warnings.is_empty());
    }

    #[test]
    fn estimated_fx_adds_a_quant_warning() {
        let mut analytics = two_asset_analytics();
        let empty = BTreeMap::new();
        let fetched = compute_portfolio_quant(&analytics, &empty, dec!(3.5));
        assert!(!fetched.warnings.iter().any(|w| w.contains("추정 값")));
        analytics.data_quality.fx_source = crate::domain::FxSource::ConfigFallback;
        analytics.data_quality.fx_estimated = true;
        let report = compute_portfolio_quant(&analytics, &empty, dec!(3.5));
        assert!(report.warnings.iter().any(|w| w.contains("추정 값")));
    }
}
