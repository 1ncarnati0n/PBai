use std::collections::BTreeMap;

use chrono::{DateTime, Utc};
use rust_decimal::{dec, Decimal};
use serde::{Deserialize, Serialize};

use crate::domain::{
    AssetClass, Currency, FxExposure, Holding, IpsPolicy, PortfolioSnapshot, Track,
};

/// Metric summary for a single asset class inside a track.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AssetClassMetric {
    pub asset_class: AssetClass,
    pub value_krw: Decimal,
    pub track_weight_pct: Decimal,
    pub target_track_weight_pct: Decimal,
    pub drift_pct: Decimal,
    pub total_portfolio_weight_pct: Decimal,
}

/// Aggregated metrics for either Track A or Track B.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct TrackAnalytics {
    pub track: Track,
    pub total_krw: Decimal,
    pub total_usd: Option<Decimal>,
    pub invested_krw: Decimal,
    pub cash_krw: Decimal,
    pub profit_loss_krw: Decimal,
    pub profit_loss_usd: Option<Decimal>,
    pub profit_loss_rate_pct: Decimal,
    pub portfolio_weight_pct: Decimal,
    pub target_weight_pct: Decimal,
    pub drift_pct: Decimal,
    pub asset_classes: Vec<AssetClassMetric>,
}

/// Underlying geography breakdown (treating KR-listed US/global ETFs as global equity exposure).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct GeographyExposureBreakdown {
    pub kr_underlying_pct: Decimal,
    pub global_underlying_pct: Decimal,
    pub cash_pct: Decimal,
}

/// Effective currency exposure (treating unhedged KR-listed global ETFs as USD-exposed).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CurrencyExposureBreakdown {
    pub krw_effective_pct: Decimal,
    pub usd_fx_effective_pct: Decimal,
}

/// Per-holding enriched view used by analytics tables and Claude context.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct HoldingMetric {
    pub symbol: String,
    pub name: String,
    pub currency: Currency,
    pub track: Track,
    pub asset_class: AssetClass,
    pub fx_exposure: FxExposure,
    pub quantity: Decimal,
    pub avg_purchase_price: Decimal,
    pub last_price: Decimal,
    pub evaluation_native: Decimal,
    pub evaluation_krw: Decimal,
    pub profit_loss_native: Decimal,
    pub profit_loss_krw: Decimal,
    pub profit_loss_rate_pct: Decimal,
    pub portfolio_weight_pct: Decimal,
    pub track_weight_pct: Decimal,
}

/// Deterministic FX-adjusted guidance for splitting new KRW contributions across Track A vs Track B.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ContributionGuidance {
    pub monthly_contribution_krw: Decimal,
    pub suggested_track_a_krw: Decimal,
    pub suggested_track_b_krw: Decimal,
    pub fx_regime: String,
    pub rationale: String,
}

/// Portfolio comparison against an earlier snapshot.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PeriodChange {
    pub prior_captured_at: DateTime<Utc>,
    pub prior_total_krw: Decimal,
    pub delta_krw: Decimal,
    pub delta_pct: Decimal,
    pub fx_delta_krw: Decimal,
    pub fx_delta_pct: Decimal,
}

/// Full deterministic quantitative analytics computed in Rust from a `PortfolioSnapshot` and `IpsPolicy`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PortfolioAnalytics {
    pub captured_at: DateTime<Utc>,
    pub account_no_masked: String,
    pub fx_usd_krw: Decimal,
    pub total_krw: Decimal,
    pub total_usd_equivalent: Decimal,
    pub total_cash_krw: Decimal,
    pub total_cash_pct: Decimal,
    pub total_profit_loss_krw: Decimal,
    pub total_profit_loss_rate_pct: Decimal,
    pub track_a: TrackAnalytics,
    pub track_b: TrackAnalytics,
    pub geography_exposure: GeographyExposureBreakdown,
    pub currency_exposure: CurrencyExposureBreakdown,
    pub holdings: Vec<HoldingMetric>,
    pub contribution_guidance: ContributionGuidance,
    pub period_change: Option<PeriodChange>,
    pub rule_warnings: Vec<String>,
}

/// Computes complete 2-Track quantitative metrics without any floating-point rounding drift.
pub fn compute_analytics(
    snapshot: &PortfolioSnapshot,
    ips: &IpsPolicy,
    prior_snapshot: Option<&PortfolioSnapshot>,
) -> PortfolioAnalytics {
    let fx = if snapshot.fx_usd_krw > Decimal::ZERO {
        snapshot.fx_usd_krw
    } else {
        dec!(1400)
    };

    let krw_cash = snapshot.cash_for(Currency::Krw);
    let usd_cash = snapshot.cash_for(Currency::Usd);
    let usd_cash_krw = round2(usd_cash * fx);

    let mut track_a_invested_krw = Decimal::ZERO;
    let mut track_a_purchase_krw = Decimal::ZERO;
    let mut track_a_pl_krw = Decimal::ZERO;

    let mut track_b_invested_usd = Decimal::ZERO;
    let mut track_b_purchase_usd = Decimal::ZERO;
    let mut track_b_pl_usd = Decimal::ZERO;

    let mut class_totals_krw: BTreeMap<u8, (AssetClass, Decimal)> = BTreeMap::new();
    let mut kr_underlying_krw = Decimal::ZERO;
    let mut global_underlying_krw = Decimal::ZERO;
    let mut krw_effective_krw = krw_cash;
    let mut usd_effective_krw = usd_cash_krw;

    for h in &snapshot.holdings {
        let eval_krw = to_krw(h.evaluation_amount, h.currency, fx);
        let purch_krw = to_krw(h.purchase_amount, h.currency, fx);
        let pl_krw = to_krw(h.profit_loss, h.currency, fx);

        match h.track {
            Track::KrwTrack => {
                track_a_invested_krw += eval_krw;
                track_a_purchase_krw += purch_krw;
                track_a_pl_krw += pl_krw;
            }
            Track::UsdDirectTrack => {
                track_b_invested_usd += h.evaluation_amount;
                track_b_purchase_usd += h.purchase_amount;
                track_b_pl_usd += h.profit_loss;
            }
        }

        let key = asset_class_sort_key(h.asset_class);
        class_totals_krw
            .entry(key)
            .and_modify(|e| e.1 += eval_krw)
            .or_insert((h.asset_class, eval_krw));

        match h.asset_class {
            AssetClass::KrEquity => kr_underlying_krw += eval_krw,
            AssetClass::KrListedGlobalEtf | AssetClass::UsEquity | AssetClass::UsEtf => {
                global_underlying_krw += eval_krw;
            }
            AssetClass::KrwCash | AssetClass::UsdCash => {}
        }

        if h.fx_exposure.is_usd_exposed() {
            usd_effective_krw += eval_krw;
        } else {
            krw_effective_krw += eval_krw;
        }
    }

    let track_a_total_krw = round2(track_a_invested_krw + krw_cash);
    let track_b_total_usd = round2(track_b_invested_usd + usd_cash);
    let track_b_total_krw = round2(track_b_total_usd * fx);
    let track_b_invested_krw = round2(track_b_invested_usd * fx);
    let track_b_purchase_krw = round2(track_b_purchase_usd * fx);
    let track_b_pl_krw = round2(track_b_pl_usd * fx);

    let total_krw = round2(track_a_total_krw + track_b_total_krw);
    let total_usd_equivalent = safe_div_round2(total_krw, fx);
    let total_cash_krw = round2(krw_cash + usd_cash_krw);
    let total_cash_pct = pct(total_cash_krw, total_krw);

    let total_purchase_krw = track_a_purchase_krw + track_b_purchase_krw;
    let total_profit_loss_krw = round2(track_a_pl_krw + track_b_pl_krw);
    let total_profit_loss_rate_pct = pct(total_profit_loss_krw, total_purchase_krw);

    let track_a_weight = pct(track_a_total_krw, total_krw);
    let track_b_weight = pct(track_b_total_krw, total_krw);

    let class_val = |c: AssetClass| -> Decimal {
        match c {
            AssetClass::KrwCash => krw_cash,
            AssetClass::UsdCash => usd_cash_krw,
            _ => class_totals_krw
                .get(&asset_class_sort_key(c))
                .map(|(_, v)| *v)
                .unwrap_or(Decimal::ZERO),
        }
    };

    let build_class_metric = |c: AssetClass, track_total: Decimal, target_in_track: Decimal| {
        let val = round2(class_val(c));
        let w_in_track = pct(val, track_total);
        AssetClassMetric {
            asset_class: c,
            value_krw: val,
            track_weight_pct: w_in_track,
            target_track_weight_pct: target_in_track,
            drift_pct: round2(w_in_track - target_in_track),
            total_portfolio_weight_pct: pct(val, total_krw),
        }
    };

    let track_a = TrackAnalytics {
        track: Track::KrwTrack,
        total_krw: track_a_total_krw,
        total_usd: None,
        invested_krw: round2(track_a_invested_krw),
        cash_krw: round2(krw_cash),
        profit_loss_krw: round2(track_a_pl_krw),
        profit_loss_usd: None,
        profit_loss_rate_pct: pct(track_a_pl_krw, track_a_purchase_krw),
        portfolio_weight_pct: track_a_weight,
        target_weight_pct: ips.target_track_a_pct,
        drift_pct: round2(track_a_weight - ips.target_track_a_pct),
        asset_classes: vec![
            build_class_metric(AssetClass::KrEquity, track_a_total_krw, ips.kr_equity_pct),
            build_class_metric(
                AssetClass::KrListedGlobalEtf,
                track_a_total_krw,
                ips.kr_listed_global_etf_pct,
            ),
            build_class_metric(AssetClass::KrwCash, track_a_total_krw, ips.krw_cash_pct),
        ],
    };

    let track_b = TrackAnalytics {
        track: Track::UsdDirectTrack,
        total_krw: track_b_total_krw,
        total_usd: Some(track_b_total_usd),
        invested_krw: track_b_invested_krw,
        cash_krw: usd_cash_krw,
        profit_loss_krw: track_b_pl_krw,
        profit_loss_usd: Some(round2(track_b_pl_usd)),
        profit_loss_rate_pct: pct(track_b_pl_usd, track_b_purchase_usd),
        portfolio_weight_pct: track_b_weight,
        target_weight_pct: ips.target_track_b_pct,
        drift_pct: round2(track_b_weight - ips.target_track_b_pct),
        asset_classes: vec![
            build_class_metric(AssetClass::UsEquity, track_b_total_krw, ips.us_equity_pct),
            build_class_metric(AssetClass::UsEtf, track_b_total_krw, ips.us_etf_pct),
            build_class_metric(AssetClass::UsdCash, track_b_total_krw, ips.usd_cash_pct),
        ],
    };

    let mut holdings: Vec<HoldingMetric> = snapshot
        .holdings
        .iter()
        .map(|h| build_holding_metric(h, fx, total_krw, track_a_total_krw, track_b_total_krw))
        .collect();
    holdings.sort_by(|a, b| b.evaluation_krw.cmp(&a.evaluation_krw));

    let geography_exposure = GeographyExposureBreakdown {
        kr_underlying_pct: pct(kr_underlying_krw, total_krw),
        global_underlying_pct: pct(global_underlying_krw, total_krw),
        cash_pct: total_cash_pct,
    };

    let currency_exposure = CurrencyExposureBreakdown {
        krw_effective_pct: pct(krw_effective_krw, total_krw),
        usd_fx_effective_pct: pct(usd_effective_krw, total_krw),
    };

    let contribution_guidance =
        compute_contribution_guidance(ips, fx, track_a.drift_pct, track_b.drift_pct);

    let period_change = prior_snapshot.map(|prior| compute_period_change(total_krw, fx, prior));

    let mut rule_warnings = Vec::new();
    for hm in &holdings {
        if hm.portfolio_weight_pct > ips.max_single_holding_pct {
            rule_warnings.push(format!(
                "단일 종목 비중 초과: {} ({}) 현재 {}% > 한도 {}%",
                hm.name, hm.symbol, hm.portfolio_weight_pct, ips.max_single_holding_pct
            ));
        }
    }
    if total_krw > Decimal::ZERO && total_cash_pct < ips.min_total_cash_pct {
        rule_warnings.push(format!(
            "현금 비중 부족: 현재 {}% < 최소 권고 {}%",
            total_cash_pct, ips.min_total_cash_pct
        ));
    }
    if track_a.drift_pct.abs() >= dec!(5) {
        rule_warnings.push(format!(
            "트랙 비중 괴리 주의: Track A {}% (목표 {}%, 괴리 {}%p)",
            track_a.portfolio_weight_pct, track_a.target_weight_pct, track_a.drift_pct
        ));
    }

    PortfolioAnalytics {
        captured_at: snapshot.captured_at,
        account_no_masked: snapshot.account_no_masked.clone(),
        fx_usd_krw: round2(fx),
        total_krw,
        total_usd_equivalent,
        total_cash_krw,
        total_cash_pct,
        total_profit_loss_krw,
        total_profit_loss_rate_pct,
        track_a,
        track_b,
        geography_exposure,
        currency_exposure,
        holdings,
        contribution_guidance,
        period_change,
        rule_warnings,
    }
}

fn build_holding_metric(
    h: &Holding,
    fx: Decimal,
    total_krw: Decimal,
    track_a_total_krw: Decimal,
    track_b_total_krw: Decimal,
) -> HoldingMetric {
    let eval_krw = round2(to_krw(h.evaluation_amount, h.currency, fx));
    let pl_krw = round2(to_krw(h.profit_loss, h.currency, fx));
    let track_denom = match h.track {
        Track::KrwTrack => track_a_total_krw,
        Track::UsdDirectTrack => track_b_total_krw,
    };

    HoldingMetric {
        symbol: h.symbol.clone(),
        name: h.name.clone(),
        currency: h.currency,
        track: h.track,
        asset_class: h.asset_class,
        fx_exposure: h.fx_exposure,
        quantity: h.quantity,
        avg_purchase_price: round2(h.avg_purchase_price),
        last_price: round2(h.last_price),
        evaluation_native: round2(h.evaluation_amount),
        evaluation_krw: eval_krw,
        profit_loss_native: round2(h.profit_loss),
        profit_loss_krw: pl_krw,
        profit_loss_rate_pct: round2(h.profit_loss_rate),
        portfolio_weight_pct: pct(eval_krw, total_krw),
        track_weight_pct: pct(eval_krw, track_denom),
    }
}

fn compute_contribution_guidance(
    ips: &IpsPolicy,
    fx: Decimal,
    track_a_drift: Decimal,
    track_b_drift: Decimal,
) -> ContributionGuidance {
    let monthly = ips.monthly_contribution_krw;

    // Start from IPS track target ratios, then tilt based on drift and FX regime.
    let mut track_a_share = ips.target_track_a_pct;

    // Tilt toward whichever track is underweight (half of drift, capped +/- 25%p).
    let drift_tilt = (track_b_drift - track_a_drift) / dec!(2);
    let drift_tilt = drift_tilt.max(dec!(-25)).min(dec!(25));
    track_a_share += drift_tilt;

    let (fx_regime, fx_tilt, fx_note) = if fx >= ips.fx_high_threshold_krw {
        (
            "고환율 구간".to_string(),
            dec!(15),
            format!(
                "현재 환율({}원)이 상단 기준({}원) 이상이므로 달러 직접 환전 부담을 줄이고 Track A(원화/국내상장 ETF) 비중을 +15%p 우대합니다.",
                round2(fx), ips.fx_high_threshold_krw
            ),
        )
    } else if fx <= ips.fx_low_threshold_krw {
        (
            "저환율 구간".to_string(),
            dec!(-15),
            format!(
                "현재 환율({}원)이 하단 기준({}원) 이하이므로 달러 매집에 유리해 Track B(미국 직접투자) 비중을 +15%p 우대합니다.",
                round2(fx), ips.fx_low_threshold_krw
            ),
        )
    } else {
        (
            "중립 환율 구간".to_string(),
            Decimal::ZERO,
            format!(
                "현재 환율({}원)이 중립 밴드({}~{}원) 내에 있어 목표 비중 괴리 보정만 적용합니다.",
                round2(fx), ips.fx_low_threshold_krw, ips.fx_high_threshold_krw
            ),
        )
    };

    track_a_share = (track_a_share + fx_tilt).max(Decimal::ZERO).min(dec!(100));
    let suggested_a = round_to_thousand(monthly * track_a_share / dec!(100));
    let suggested_b = monthly - suggested_a;

    ContributionGuidance {
        monthly_contribution_krw: monthly,
        suggested_track_a_krw: suggested_a,
        suggested_track_b_krw: suggested_b,
        fx_regime,
        rationale: fx_note,
    }
}

fn compute_period_change(
    current_total_krw: Decimal,
    current_fx: Decimal,
    prior: &PortfolioSnapshot,
) -> PeriodChange {
    let prior_fx = if prior.fx_usd_krw > Decimal::ZERO {
        prior.fx_usd_krw
    } else {
        current_fx
    };

    let prior_holdings_krw: Decimal = prior
        .holdings
        .iter()
        .map(|h| to_krw(h.evaluation_amount, h.currency, prior_fx))
        .sum();
    let prior_cash_krw =
        prior.cash_for(Currency::Krw) + (prior.cash_for(Currency::Usd) * prior_fx);
    let prior_total_krw = round2(prior_holdings_krw + prior_cash_krw);

    let delta_krw = round2(current_total_krw - prior_total_krw);
    let delta_pct = pct(delta_krw, prior_total_krw);
    let fx_delta_krw = round2(current_fx - prior_fx);
    let fx_delta_pct = pct(fx_delta_krw, prior_fx);

    PeriodChange {
        prior_captured_at: prior.captured_at,
        prior_total_krw,
        delta_krw,
        delta_pct,
        fx_delta_krw,
        fx_delta_pct,
    }
}

fn to_krw(amount: Decimal, currency: Currency, fx: Decimal) -> Decimal {
    match currency {
        Currency::Krw => amount,
        Currency::Usd => amount * fx,
    }
}

fn asset_class_sort_key(c: AssetClass) -> u8 {
    match c {
        AssetClass::KrEquity => 1,
        AssetClass::KrListedGlobalEtf => 2,
        AssetClass::KrwCash => 3,
        AssetClass::UsEquity => 4,
        AssetClass::UsEtf => 5,
        AssetClass::UsdCash => 6,
    }
}

fn pct(numerator: Decimal, denominator: Decimal) -> Decimal {
    if denominator <= Decimal::ZERO {
        Decimal::ZERO
    } else {
        round2((numerator * dec!(100)) / denominator)
    }
}

fn safe_div_round2(numerator: Decimal, denominator: Decimal) -> Decimal {
    if denominator <= Decimal::ZERO {
        Decimal::ZERO
    } else {
        round2(numerator / denominator)
    }
}

fn round2(val: Decimal) -> Decimal {
    val.round_dp(2)
}

fn round_to_thousand(val: Decimal) -> Decimal {
    if val <= Decimal::ZERO {
        return Decimal::ZERO;
    }
    (val / dec!(1000)).round_dp(0) * dec!(1000)
}

#[cfg(test)]
mod tests {
    use uuid::Uuid;

    use super::*;
    use crate::domain::CashBalance;

    fn sample_snapshot() -> PortfolioSnapshot {
        PortfolioSnapshot {
            id: Uuid::new_v4(),
            captured_at: Utc::now(),
            account_seq: 1,
            account_no_masked: "1234***8901".to_string(),
            fx_usd_krw: dec!(1400),
            holdings: vec![
                Holding {
                    symbol: "005930".to_string(),
                    name: "삼성전자".to_string(),
                    currency: Currency::Krw,
                    track: Track::KrwTrack,
                    asset_class: AssetClass::KrEquity,
                    fx_exposure: FxExposure::KrwPure,
                    quantity: dec!(10),
                    avg_purchase_price: dec!(70000),
                    last_price: dec!(75000),
                    evaluation_amount: dec!(750000),
                    purchase_amount: dec!(700000),
                    profit_loss: dec!(50000),
                    profit_loss_rate: dec!(7.14),
                },
                Holding {
                    symbol: "360750".to_string(),
                    name: "TIGER 미국S&P500".to_string(),
                    currency: Currency::Krw,
                    track: Track::KrwTrack,
                    asset_class: AssetClass::KrListedGlobalEtf,
                    fx_exposure: FxExposure::KrwUnhedgedGlobal,
                    quantity: dec!(100),
                    avg_purchase_price: dec!(18000),
                    last_price: dec!(20000),
                    evaluation_amount: dec!(2000000),
                    purchase_amount: dec!(1800000),
                    profit_loss: dec!(200000),
                    profit_loss_rate: dec!(11.11),
                },
                Holding {
                    symbol: "VOO".to_string(),
                    name: "Vanguard S&P 500 ETF".to_string(),
                    currency: Currency::Usd,
                    track: Track::UsdDirectTrack,
                    asset_class: AssetClass::UsEtf,
                    fx_exposure: FxExposure::UsdDirect,
                    quantity: dec!(4),
                    avg_purchase_price: dec!(450),
                    last_price: dec!(500),
                    evaluation_amount: dec!(2000),
                    purchase_amount: dec!(1800),
                    profit_loss: dec!(200),
                    profit_loss_rate: dec!(11.11),
                },
            ],
            cash: vec![
                CashBalance {
                    currency: Currency::Krw,
                    buying_power: dec!(250000),
                },
                CashBalance {
                    currency: Currency::Usd,
                    buying_power: dec!(500),
                },
            ],
        }
    }

    #[test]
    fn computes_two_track_and_effective_fx_exposure() {
        let snap = sample_snapshot();
        let ips = IpsPolicy::default();
        let a = compute_analytics(&snap, &ips, None);

        // Track A: 750k + 2000k + 250k = 3,000,000 KRW
        assert_eq!(a.track_a.total_krw, dec!(3000000.00));
        // Track B: (2000 + 500) USD * 1400 = 3,500,000 KRW
        assert_eq!(a.track_b.total_usd, Some(dec!(2500.00)));
        assert_eq!(a.track_b.total_krw, dec!(3500000.00));
        assert_eq!(a.total_krw, dec!(6500000.00));

        // USD FX exposed = TIGER 미국S&P500 (2,000,000) + Track B (3,500,000) = 5,500,000 / 6,500,000 = 84.62%
        assert_eq!(a.currency_exposure.usd_fx_effective_pct, dec!(84.62));
        assert_eq!(a.currency_exposure.krw_effective_pct, dec!(15.38));

        // Single holding concentration: VOO is 2.8M / 6.5M = 43.08% > 20%
        assert!(!a.rule_warnings.is_empty());
    }
}
