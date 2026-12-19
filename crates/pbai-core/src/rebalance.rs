use std::collections::{BTreeMap, HashMap};

use rust_decimal::{dec, Decimal};
use serde::{Deserialize, Serialize};

use crate::analytics::{HoldingMetric, PortfolioAnalytics};
use crate::domain::{AssetClass, Currency, FxSource, IpsPolicy, Track};

fn target_class_pct(ips: &IpsPolicy, class: AssetClass) -> Decimal {
    match class {
        AssetClass::KrEquity => ips.kr_equity_pct,
        AssetClass::KrListedGlobalEtf => ips.kr_listed_global_etf_pct,
        AssetClass::KrwCash => ips.krw_cash_pct,
        AssetClass::UsEquity => ips.us_equity_pct,
        AssetClass::UsEtf => ips.us_etf_pct,
        AssetClass::UsdCash => ips.usd_cash_pct,
    }
}

/// Rebalancing strategy mode (strictly Read-Only simulation; no orders are sent).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum RebalanceMode {
    /// Deploys only incoming cash (and optional excess cash above minimum floor), zero sells.
    CashOnly,
    /// Trims positions above `max_single_holding_pct` first, then deploys cash + trim proceeds.
    CashFirstWithTrim,
}

impl RebalanceMode {
    pub fn label_ko(&self) -> &'static str {
        match self {
            RebalanceMode::CashOnly => "현금 우선 무매도 (Cash-Only)",
            RebalanceMode::CashFirstWithTrim => "비중 초과 축소 + 현금 배분 (Cash-First Trim)",
        }
    }
}

/// Direction of a simulated rebalancing suggestion.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum RebalanceSide {
    Buy,
    Trim,
}

impl RebalanceSide {
    pub fn label_ko(&self) -> &'static str {
        match self {
            RebalanceSide::Buy => "매수 권장",
            RebalanceSide::Trim => "비중 축소",
        }
    }
}

/// Input parameters for the 2-Track Cash-First rebalancing simulator.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RebalanceRequest {
    pub new_cash_krw: Decimal,
    pub use_excess_cash: bool,
    pub mode: RebalanceMode,
    pub fee_bps_krw: Decimal,
    pub fee_bps_usd: Decimal,
    pub fx_spread_bps: Decimal,
}

impl Default for RebalanceRequest {
    fn default() -> Self {
        Self {
            new_cash_krw: Decimal::ZERO,
            use_excess_cash: false,
            mode: RebalanceMode::CashOnly,
            fee_bps_krw: dec!(1.5),
            fee_bps_usd: dec!(10.0),
            fx_spread_bps: dec!(15.0),
        }
    }
}

/// Simulated order suggestion for a single holding (for manual execution in Toss WTS/App).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RebalanceOrderSuggestion {
    pub track: Track,
    pub symbol: String,
    pub name: String,
    pub currency: Currency,
    pub asset_class: AssetClass,
    pub side: RebalanceSide,
    pub unit_price_native: Decimal,
    pub estimated_shares: Decimal,
    pub suggested_native: Decimal,
    pub suggested_krw: Decimal,
    pub estimated_fee_krw: Decimal,
    pub before_weight_pct: Decimal,
    pub after_weight_pct: Decimal,
    pub rationale: String,
}

/// Complete before/after rebalancing simulation plan.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RebalancePlan {
    pub mode: RebalanceMode,
    pub fx_usd_krw: Decimal,
    /// Source of `fx_usd_krw`. Always written for new plans; stored plans from before this field
    /// read as `Unknown`. Only `Fetched` plans may be saved.
    #[serde(default)]
    pub fx_source: FxSource,
    pub new_cash_krw: Decimal,
    pub excess_cash_deployed_krw: Decimal,
    pub total_deployable_krw: Decimal,
    pub allocated_track_a_krw: Decimal,
    pub allocated_track_b_krw: Decimal,
    pub total_buy_krw: Decimal,
    pub total_trim_krw: Decimal,
    pub estimated_total_fee_krw: Decimal,
    pub unallocated_cash_krw: Decimal,
    pub before_track_a_pct: Decimal,
    pub after_track_a_pct: Decimal,
    pub before_track_b_pct: Decimal,
    pub after_track_b_pct: Decimal,
    pub before_cash_pct: Decimal,
    pub after_cash_pct: Decimal,
    pub drift_l1_before_pct: Decimal,
    pub drift_l1_after_pct: Decimal,
    pub suggestions: Vec<RebalanceOrderSuggestion>,
    pub notes: Vec<String>,
}

fn round0(d: Decimal) -> Decimal {
    d.round_dp(0)
}

fn round2(d: Decimal) -> Decimal {
    d.round_dp(2)
}

fn pct(part: Decimal, total: Decimal) -> Decimal {
    if total <= Decimal::ZERO {
        Decimal::ZERO
    } else {
        ((part * dec!(100)) / total).round_dp(2)
    }
}

/// Why a rebalancing plan was not produced. A cash-use plan needs every cash balance.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RebalanceWithheld {
    pub reason: String,
}

impl std::fmt::Display for RebalanceWithheld {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "리밸런싱 보류: {}", self.reason)
    }
}

/// Simulates a Cash-First 2-Track rebalancing plan respecting `min_total_cash_pct` floor
/// and `max_single_holding_pct` single-position cap.
///
/// Returns `Err` instead of a plan when a cash balance is missing, because every cash-use figure
/// (deployable excess cash, floors, post-trade cash) would otherwise treat it as zero.
pub fn simulate_rebalance(
    analytics: &PortfolioAnalytics,
    ips: &IpsPolicy,
    req: &RebalanceRequest,
) -> Result<RebalancePlan, RebalanceWithheld> {
    if let Some(reason) = analytics.data_quality.cash_withheld_reason() {
        return Err(RebalanceWithheld { reason });
    }
    let (Some(total_cash_krw), Some(cash_a_before), Some(before_cash_pct)) = (
        analytics.total_cash_krw,
        analytics.track_a.cash_krw,
        analytics.total_cash_pct,
    ) else {
        return Err(RebalanceWithheld {
            reason: "현금 잔액 미확인".to_string(),
        });
    };

    let (fx, fx_source) = if analytics.fx_usd_krw > Decimal::ZERO {
        (analytics.fx_usd_krw, analytics.data_quality.fx_source)
    } else {
        (dec!(1400), FxSource::ConfigFallback)
    };
    let fx_note = (!fx_source.is_fetched()).then(|| {
        format!(
            "USD/KRW {}원은 {}입니다: 추정 환율 기준 계획이며 저장하지 않습니다.",
            fx,
            fx_source.label_ko()
        )
    });
    let new_cash_krw = req.new_cash_krw.max(Decimal::ZERO);
    let v_post = (analytics.total_krw + new_cash_krw).max(Decimal::ZERO);

    let before_track_a_pct = analytics.track_a.portfolio_weight_pct;
    let before_track_b_pct = analytics.track_b.portfolio_weight_pct;
    let drift_l1_before_pct =
        (analytics.track_a.drift_pct.abs() + analytics.track_b.drift_pct.abs()).round_dp(2);

    if v_post <= Decimal::ZERO || analytics.holdings.is_empty() {
        return Ok(RebalancePlan {
            mode: req.mode,
            fx_usd_krw: fx,
            fx_source,
            new_cash_krw,
            excess_cash_deployed_krw: Decimal::ZERO,
            total_deployable_krw: Decimal::ZERO,
            allocated_track_a_krw: Decimal::ZERO,
            allocated_track_b_krw: Decimal::ZERO,
            total_buy_krw: Decimal::ZERO,
            total_trim_krw: Decimal::ZERO,
            estimated_total_fee_krw: Decimal::ZERO,
            unallocated_cash_krw: new_cash_krw,
            before_track_a_pct,
            after_track_a_pct: before_track_a_pct,
            before_track_b_pct,
            after_track_b_pct: before_track_b_pct,
            before_cash_pct,
            after_cash_pct: before_cash_pct,
            drift_l1_before_pct,
            drift_l1_after_pct: drift_l1_before_pct,
            suggestions: Vec::new(),
            notes: std::iter::once("시뮬레이션할 보유 종목 또는 자산 규모가 없습니다.".to_string())
                .chain(fx_note)
                .collect(),
        });
    }

    let min_cash_floor = (v_post * ips.min_total_cash_pct) / dec!(100);
    let excess_cash_deployed_krw = if req.use_excess_cash {
        (total_cash_krw - min_cash_floor)
            .max(Decimal::ZERO)
            .round_dp(0)
    } else {
        Decimal::ZERO
    };

    let mut notes: Vec<String> = fx_note.into_iter().collect();
    let mut suggestions = Vec::new();
    let mut holding_deltas_krw: BTreeMap<String, Decimal> = BTreeMap::new();
    let mut total_trim_krw = Decimal::ZERO;
    let mut trim_proceeds_net_krw = Decimal::ZERO;
    let mut total_fee_krw = Decimal::ZERO;

    let max_holding_cap_krw = (v_post * ips.max_single_holding_pct) / dec!(100);

    // Step 1: Optional overweight single-holding trims in `CashFirstWithTrim` mode
    if req.mode == RebalanceMode::CashFirstWithTrim {
        for h in &analytics.holdings {
            if h.portfolio_weight_pct > ips.max_single_holding_pct
                && h.evaluation_krw > max_holding_cap_krw
                && h.last_price > Decimal::ZERO
            {
                let excess_krw = h.evaluation_krw - max_holding_cap_krw;
                let (shares, trim_native, trim_krw, fee_bps) = match h.currency {
                    Currency::Krw => {
                        let sh = (excess_krw / h.last_price).trunc().max(Decimal::ZERO);
                        let amt = round0(sh * h.last_price);
                        (sh, amt, amt, req.fee_bps_krw)
                    }
                    Currency::Usd => {
                        let sh = (excess_krw / (h.last_price * fx))
                            .round_dp(2)
                            .max(Decimal::ZERO);
                        let nat = round2(sh * h.last_price);
                        let krw = round0(nat * fx);
                        (sh, nat, krw, req.fee_bps_usd + req.fx_spread_bps)
                    }
                };
                if trim_krw > Decimal::ZERO && shares > Decimal::ZERO {
                    let fee = round0((trim_krw * fee_bps) / dec!(10000));
                    total_trim_krw += trim_krw;
                    trim_proceeds_net_krw += (trim_krw - fee).max(Decimal::ZERO);
                    total_fee_krw += fee;
                    holding_deltas_krw.insert(h.symbol.clone(), -trim_krw);

                    let after_val = (h.evaluation_krw - trim_krw).max(Decimal::ZERO);
                    suggestions.push(RebalanceOrderSuggestion {
                        track: h.track,
                        symbol: h.symbol.clone(),
                        name: h.name.clone(),
                        currency: h.currency,
                        asset_class: h.asset_class,
                        side: RebalanceSide::Trim,
                        unit_price_native: h.last_price,
                        estimated_shares: shares,
                        suggested_native: trim_native,
                        suggested_krw: trim_krw,
                        estimated_fee_krw: fee,
                        before_weight_pct: h.portfolio_weight_pct,
                        after_weight_pct: pct(after_val, v_post),
                        rationale: format!(
                            "단일 종목 비중({}%)이 IPS 상한({}%)을 초과하여 일부 축소",
                            h.portfolio_weight_pct, ips.max_single_holding_pct
                        ),
                    });
                }
            }
        }
    }

    let total_deployable_krw = new_cash_krw + excess_cash_deployed_krw + trim_proceeds_net_krw;
    if total_deployable_krw <= Decimal::ZERO {
        notes.push("배분 가능한 신규/초과 현금이 없습니다.".to_string());
    }

    // Step 2: Determine Track A vs Track B post-trim current value and post-deploy targets
    let track_delta_trim = |tr: Track| -> Decimal {
        analytics
            .holdings
            .iter()
            .filter(|h| h.track == tr)
            .filter_map(|h| holding_deltas_krw.get(&h.symbol).copied())
            .sum()
    };
    let track_a_post_trim = analytics.track_a.invested_krw + track_delta_trim(Track::KrwTrack);
    let track_b_post_trim = analytics.track_b.invested_krw + track_delta_trim(Track::UsdDirectTrack);

    let invested_target_ratio = (dec!(100) - ips.min_total_cash_pct).max(dec!(10)) / dec!(100);
    let target_a_krw = (v_post * invested_target_ratio * ips.target_track_a_pct) / dec!(100);
    let target_b_krw = (v_post * invested_target_ratio * ips.target_track_b_pct) / dec!(100);

    let mut def_a = (target_a_krw - track_a_post_trim).max(Decimal::ZERO);
    let mut def_b = (target_b_krw - track_b_post_trim).max(Decimal::ZERO);

    // Apply mild FX regime tilt when both tracks can accept inflows
    let fx_tilt_low = fx <= ips.fx_low_threshold_krw;
    let fx_tilt_high = fx >= ips.fx_high_threshold_krw;
    if def_a > Decimal::ZERO && def_b > Decimal::ZERO {
        if fx_tilt_low {
            def_b *= dec!(1.20);
            notes.push(format!(
                "저환율 구간(USD/KRW {} <= {}): Track B 달러 매집 비중을 소폭 우대합니다.",
                fx, ips.fx_low_threshold_krw
            ));
        } else if fx_tilt_high {
            def_a *= dec!(1.20);
            notes.push(format!(
                "고환율 구간(USD/KRW {} >= {}): Track A 원화 자산 매수를 소폭 우대합니다.",
                fx, ips.fx_high_threshold_krw
            ));
        }
    }

    let (budget_a_krw, budget_b_krw) = if def_a + def_b > Decimal::ZERO {
        let ratio_a = def_a / (def_a + def_b);
        let a_alloc = round0(total_deployable_krw * ratio_a);
        let b_alloc = (total_deployable_krw - a_alloc).max(Decimal::ZERO);
        (a_alloc, b_alloc)
    } else {
        // Fallback to IPS track target split if both already exceed target invested ratio
        let ratio_a = ips.target_track_a_pct / dec!(100);
        let a_alloc = round0(total_deployable_krw * ratio_a);
        let b_alloc = (total_deployable_krw - a_alloc).max(Decimal::ZERO);
        (a_alloc, b_alloc)
    };

    // Step 3: Allocate each track's buy budget across asset classes & holdings under cap
    let mut total_buy_krw = Decimal::ZERO;
    let mut allocated_track_a_krw = Decimal::ZERO;
    let mut allocated_track_b_krw = Decimal::ZERO;

    for (track, track_budget) in [
        (Track::KrwTrack, budget_a_krw),
        (Track::UsdDirectTrack, budget_b_krw),
    ] {
        if track_budget <= Decimal::ZERO {
            continue;
        }
        let track_holdings: Vec<&HoldingMetric> = analytics
            .holdings
            .iter()
            .filter(|h| h.track == track && h.last_price > Decimal::ZERO)
            .collect();
        if track_holdings.is_empty() {
            continue;
        }

        let track_total_after_budget = track_holdings
            .iter()
            .map(|h| h.evaluation_krw + holding_deltas_krw.get(&h.symbol).copied().unwrap_or(Decimal::ZERO))
            .sum::<Decimal>()
            + track_budget;

        // Compute underweight gap per holding based on asset class targets and single-holding cap
        let mut class_current: HashMap<AssetClass, Decimal> = HashMap::new();
        for h in &track_holdings {
            let cur = h.evaluation_krw
                + holding_deltas_krw
                    .get(&h.symbol)
                    .copied()
                    .unwrap_or(Decimal::ZERO);
            *class_current.entry(h.asset_class).or_default() += cur;
        }

        let mut eligible: Vec<(&HoldingMetric, Decimal)> = Vec::new();
        for h in &track_holdings {
            let cur_val = h.evaluation_krw
                + holding_deltas_krw
                    .get(&h.symbol)
                    .copied()
                    .unwrap_or(Decimal::ZERO);
            let headroom = (max_holding_cap_krw - cur_val).max(Decimal::ZERO);
            if headroom <= Decimal::ZERO {
                continue;
            }
            let target_cls_pct = target_class_pct(ips, h.asset_class);
            let target_cls_krw = (track_total_after_budget * target_cls_pct) / dec!(100);
            let cur_cls_krw = class_current
                .get(&h.asset_class)
                .copied()
                .unwrap_or(Decimal::ZERO);
            let cls_gap = (target_cls_krw - cur_cls_krw).max(dec!(1));
            eligible.push((h, cls_gap.min(headroom)));
        }

        if eligible.is_empty() {
            notes.push(format!(
                "{} 내 모든 종목이 단일 종목 비중 상한({}%)에 도달했습니다.",
                track.label(),
                ips.max_single_holding_pct
            ));
            continue;
        }

        let score_sum: Decimal = eligible.iter().map(|(_, s)| *s).sum();
        let mut remaining_track_budget = track_budget;

        for (idx, (h, score)) in eligible.iter().enumerate() {
            if remaining_track_budget <= Decimal::ZERO {
                break;
            }
            let cur_val = h.evaluation_krw
                + holding_deltas_krw
                    .get(&h.symbol)
                    .copied()
                    .unwrap_or(Decimal::ZERO);
            let headroom = (max_holding_cap_krw - cur_val).max(Decimal::ZERO);
            let desired_krw = if idx + 1 == eligible.len() {
                remaining_track_budget
            } else if score_sum > Decimal::ZERO {
                round0((track_budget * *score) / score_sum)
            } else {
                round0(track_budget / Decimal::from(eligible.len() as u64))
            }
            .min(remaining_track_budget)
            .min(headroom);

            let (shares, buy_native, buy_krw, fee_bps) = match h.currency {
                Currency::Krw => {
                    let sh = (desired_krw / h.last_price).trunc().max(Decimal::ZERO);
                    let amt = round0(sh * h.last_price);
                    (sh, amt, amt, req.fee_bps_krw)
                }
                Currency::Usd => {
                    let sh = (desired_krw / (h.last_price * fx))
                        .round_dp(2)
                        .max(Decimal::ZERO);
                    let nat = round2(sh * h.last_price);
                    let krw = round0(nat * fx);
                    (sh, nat, krw, req.fee_bps_usd + req.fx_spread_bps)
                }
            };

            if buy_krw <= Decimal::ZERO || shares <= Decimal::ZERO {
                continue;
            }

            let fee = round0((buy_krw * fee_bps) / dec!(10000));
            remaining_track_budget = (remaining_track_budget - buy_krw).max(Decimal::ZERO);
            total_buy_krw += buy_krw;
            total_fee_krw += fee;
            match track {
                Track::KrwTrack => allocated_track_a_krw += buy_krw,
                Track::UsdDirectTrack => allocated_track_b_krw += buy_krw,
            }
            *holding_deltas_krw.entry(h.symbol.clone()).or_default() += buy_krw;

            suggestions.push(RebalanceOrderSuggestion {
                track,
                symbol: h.symbol.clone(),
                name: h.name.clone(),
                currency: h.currency,
                asset_class: h.asset_class,
                side: RebalanceSide::Buy,
                unit_price_native: h.last_price,
                estimated_shares: shares,
                suggested_native: buy_native,
                suggested_krw: buy_krw,
                estimated_fee_krw: fee,
                before_weight_pct: h.portfolio_weight_pct,
                after_weight_pct: pct(cur_val + buy_krw, v_post),
                rationale: format!(
                    "{} · {} 목표 비중 보강 (상한 {}% 이내)",
                    track.label(),
                    h.asset_class.label(),
                    ips.max_single_holding_pct
                ),
            });
        }
    }

    // Compute exact post-rebalance weights

    let trim_a: Decimal = analytics
        .holdings
        .iter()
        .filter(|h| h.track == Track::KrwTrack)
        .filter_map(|h| holding_deltas_krw.get(&h.symbol).copied().filter(|d| *d < Decimal::ZERO))
        .sum::<Decimal>()
        .abs();

    let after_track_a_invested = track_a_post_trim + allocated_track_a_krw;
    let after_track_b_invested = track_b_post_trim + allocated_track_b_krw;

    // Total remaining cash = prior cash + incoming cash + trims - buys - fees
    let total_cash_after = (total_cash_krw + new_cash_krw + total_trim_krw
        - total_buy_krw
        - total_fee_krw)
        .max(Decimal::ZERO);

    // Track weight calculation mirrors `analytics.rs` convention (invested + remaining track cash)
    let unallocated_cash_krw = (total_deployable_krw - total_buy_krw).max(Decimal::ZERO);
    let after_track_a_total = after_track_a_invested
        + (cash_a_before + new_cash_krw + trim_a - allocated_track_a_krw)
            .clamp(Decimal::ZERO, total_cash_after);
    let after_track_b_total = (v_post - after_track_a_total).max(after_track_b_invested);

    let v_after = (after_track_a_invested + after_track_b_invested + total_cash_after).max(Decimal::ONE);
    let after_track_a_pct = pct(after_track_a_total.min(v_after), v_after);
    let after_track_b_pct = pct(after_track_b_total.min(v_after), v_after);
    let after_cash_pct = pct(total_cash_after, v_after);

    let drift_l1_after_pct = ((after_track_a_pct - ips.target_track_a_pct).abs()
        + (after_track_b_pct - ips.target_track_b_pct).abs())
    .round_dp(2);

    if suggestions.is_empty() {
        notes.push("예산 또는 종목 단가 제약으로 실행 가능한 매수/매도 제안이 생성되지 않았습니다.".to_string());
    }

    Ok(RebalancePlan {
        mode: req.mode,
        fx_usd_krw: fx,
        fx_source,
        new_cash_krw,
        excess_cash_deployed_krw,
        total_deployable_krw,
        allocated_track_a_krw,
        allocated_track_b_krw,
        total_buy_krw,
        total_trim_krw,
        estimated_total_fee_krw: total_fee_krw,
        unallocated_cash_krw,
        before_track_a_pct,
        after_track_a_pct,
        before_track_b_pct,
        after_track_b_pct,
        before_cash_pct,
        after_cash_pct,
        drift_l1_before_pct,
        drift_l1_after_pct,
        suggestions,
        notes,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::analytics::compute_analytics;
    use crate::domain::{CashBalance, FxExposure, Holding, PortfolioSnapshot};
    use chrono::Utc;
    use uuid::Uuid;

    fn sample_analytics(krw_val: i64, usd_val: i64, cash_krw: i64) -> PortfolioAnalytics {
        sample_analytics_with_cash(
            krw_val,
            usd_val,
            vec![
                CashBalance {
                    currency: Currency::Krw,
                    buying_power: Decimal::from(cash_krw),
                },
                // The original fixture had no USD entry, which used to read as 0; keep that a
                // real, known zero.
                CashBalance {
                    currency: Currency::Usd,
                    buying_power: Decimal::ZERO,
                },
            ],
        )
    }

    fn sample_analytics_with_cash(
        krw_val: i64,
        usd_val: i64,
        cash: Vec<CashBalance>,
    ) -> PortfolioAnalytics {
        let snap = PortfolioSnapshot::new(
            Uuid::new_v4(),
            Utc::now(),
            1,
            "123***789".to_string(),
            crate::domain::FxRate::fetched(dec!(1400)),
            vec![
                Holding {
                    symbol: "005930".to_string(),
                    name: "삼성전자".to_string(),
                    currency: Currency::Krw,
                    track: Track::KrwTrack,
                    asset_class: AssetClass::KrEquity,
                    fx_exposure: FxExposure::KrwPure,
                    quantity: Decimal::from(krw_val / 70000),
                    avg_purchase_price: dec!(68000),
                    last_price: dec!(70000),
                    evaluation_amount: Decimal::from(krw_val),
                    purchase_amount: Decimal::from(krw_val),
                    profit_loss: Decimal::ZERO,
                    profit_loss_rate: Decimal::ZERO,
                },
                Holding {
                    symbol: "VOO".to_string(),
                    name: "Vanguard S&P 500".to_string(),
                    currency: Currency::Usd,
                    track: Track::UsdDirectTrack,
                    asset_class: AssetClass::UsEtf,
                    fx_exposure: FxExposure::UsdDirect,
                    quantity: Decimal::from(usd_val / 500),
                    avg_purchase_price: dec!(480),
                    last_price: dec!(500),
                    evaluation_amount: Decimal::from(usd_val),
                    purchase_amount: Decimal::from(usd_val),
                    profit_loss: Decimal::ZERO,
                    profit_loss_rate: Decimal::ZERO,
                },
            ],
            cash,
        );
        compute_analytics(&snap, &IpsPolicy::default(), None)
    }

    #[test]
    fn cash_only_rebalance_buys_without_trims_and_reduces_drift() {
        // Track A ~7.5M vs Track B ~1.4M (heavily overweight Track A)
        let analytics = sample_analytics(7_000_000, 1000, 500_000);
        let ips = IpsPolicy {
            target_track_a_pct: dec!(50),
            target_track_b_pct: dec!(50),
            max_single_holding_pct: dec!(70),
            ..IpsPolicy::default()
        };

        let plan = simulate_rebalance(
            &analytics,
            &ips,
            &RebalanceRequest {
                new_cash_krw: dec!(2_000_000),
                use_excess_cash: false,
                mode: RebalanceMode::CashOnly,
                ..RebalanceRequest::default()
            },
        )
        .expect("plan");

        assert_eq!(plan.total_trim_krw, Decimal::ZERO);
        assert!(plan.suggestions.iter().all(|s| s.side == RebalanceSide::Buy));
        assert!(plan.allocated_track_b_krw > plan.allocated_track_a_krw);
        assert!(plan.drift_l1_after_pct < plan.drift_l1_before_pct);
    }

    #[test]
    fn cash_first_with_trim_reduces_overweight_single_holding() {
        let analytics = sample_analytics(7_000_000, 1000, 500_000);
        let ips = IpsPolicy {
            max_single_holding_pct: dec!(35),
            ..IpsPolicy::default()
        };

        let plan = simulate_rebalance(
            &analytics,
            &ips,
            &RebalanceRequest {
                new_cash_krw: dec!(500_000),
                use_excess_cash: false,
                mode: RebalanceMode::CashFirstWithTrim,
                ..RebalanceRequest::default()
            },
        )
        .expect("plan");

        assert!(plan.total_trim_krw > Decimal::ZERO);
        assert!(plan.suggestions.iter().any(|s| s.side == RebalanceSide::Trim && s.symbol == "005930"));
        assert!(plan.total_buy_krw > Decimal::ZERO);
    }

    #[test]
    fn respects_min_cash_floor_when_deploying_excess_cash() {
        let analytics = sample_analytics(5_600_000, 2000, 2_000_000);
        let ips = IpsPolicy {
            min_total_cash_pct: dec!(10),
            max_single_holding_pct: dec!(60),
            ..IpsPolicy::default()
        };
        let plan = simulate_rebalance(
            &analytics,
            &ips,
            &RebalanceRequest {
                new_cash_krw: Decimal::ZERO,
                use_excess_cash: true,
                mode: RebalanceMode::CashOnly,
                ..RebalanceRequest::default()
            },
        )
        .expect("plan");
        assert!(plan.excess_cash_deployed_krw > Decimal::ZERO);
        assert!(plan.after_cash_pct >= dec!(9.5));
    }

    #[test]
    fn missing_cash_withholds_the_cash_use_plan() {
        let analytics = sample_analytics_with_cash(
            5_600_000,
            2000,
            vec![CashBalance {
                currency: Currency::Krw,
                buying_power: dec!(2_000_000),
            }],
        );
        let withheld = simulate_rebalance(
            &analytics,
            &IpsPolicy::default(),
            &RebalanceRequest {
                use_excess_cash: true,
                ..RebalanceRequest::default()
            },
        )
        .expect_err("plan must be withheld");
        assert!(withheld.reason.contains("USD 현금 빠짐"));
    }

    #[test]
    fn plan_carries_fx_source_and_marks_estimates() {
        let ips = IpsPolicy::default();
        let req = RebalanceRequest::default();
        let fetched = simulate_rebalance(&sample_analytics(5_600_000, 2000, 2_000_000), &ips, &req)
            .expect("plan");
        assert_eq!(fetched.fx_source, FxSource::Fetched);
        assert!(!fetched.notes.iter().any(|n| n.contains("추정 환율")));

        let mut estimated = sample_analytics(5_600_000, 2000, 2_000_000);
        estimated.data_quality.fx_source = FxSource::ConfigFallback;
        estimated.data_quality.fx_estimated = true;
        let plan = simulate_rebalance(&estimated, &ips, &req).expect("plan");
        assert_eq!(plan.fx_source, FxSource::ConfigFallback);
        assert!(plan.notes.iter().any(|n| n.contains("추정 환율 기준 계획")));

        let mut zero_fx = sample_analytics(5_600_000, 2000, 2_000_000);
        zero_fx.fx_usd_krw = Decimal::ZERO;
        let plan = simulate_rebalance(&zero_fx, &ips, &req).expect("plan");
        assert_eq!(plan.fx_usd_krw, dec!(1400));
        assert_eq!(plan.fx_source, FxSource::ConfigFallback);
    }
}
