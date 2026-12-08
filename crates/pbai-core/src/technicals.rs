use rust_decimal::prelude::ToPrimitive;
use rust_decimal::{dec, Decimal};
use serde::{Deserialize, Serialize};

/// Normalized OHLCV bar (oldest-first when passed to `compute_technicals`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct OhlcBar {
    pub timestamp: String,
    pub open: Decimal,
    pub high: Decimal,
    pub low: Decimal,
    pub close: Decimal,
    pub volume: Decimal,
}

/// Quantitative technical indicators computed deterministically in Rust from daily OHLCV bars.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct TechnicalSummary {
    pub symbol: String,
    pub bars_count: usize,
    pub last_close: Decimal,
    pub ma20: Option<Decimal>,
    pub ma60: Option<Decimal>,
    pub rsi14: Option<Decimal>,
    pub volatility_20d_pct: Option<Decimal>,
    pub period_high: Decimal,
    pub drawdown_from_high_pct: Decimal,
}

/// Computes `MA20`, `MA60`, Wilder `RSI(14)`, 20-day annualized volatility (%),
/// period high, and drawdown from period high (%) from `bars_oldest_first`.
pub fn compute_technicals(symbol: &str, bars_oldest_first: &[OhlcBar]) -> Option<TechnicalSummary> {
    if bars_oldest_first.is_empty() {
        return None;
    }

    let closes: Vec<Decimal> = bars_oldest_first.iter().map(|b| b.close).collect();
    let last_close = *closes.last()?;
    let period_high = bars_oldest_first
        .iter()
        .map(|b| b.high)
        .max()
        .unwrap_or(last_close);

    let drawdown_from_high_pct = if period_high > Decimal::ZERO {
        (((last_close - period_high) * dec!(100)) / period_high).round_dp(2)
    } else {
        Decimal::ZERO
    };

    let ma20 = moving_average(&closes, 20);
    let ma60 = moving_average(&closes, 60);
    let rsi14 = wilder_rsi14(&closes);
    let volatility_20d_pct = annualized_vol_20d(&closes);

    Some(TechnicalSummary {
        symbol: symbol.to_string(),
        bars_count: bars_oldest_first.len(),
        last_close: last_close.round_dp(2),
        ma20,
        ma60,
        rsi14,
        volatility_20d_pct,
        period_high: period_high.round_dp(2),
        drawdown_from_high_pct,
    })
}

fn moving_average(closes: &[Decimal], period: usize) -> Option<Decimal> {
    if closes.len() < period || period == 0 {
        return None;
    }
    let slice = &closes[closes.len() - period..];
    let sum: Decimal = slice.iter().copied().sum();
    Some((sum / Decimal::from(period as u64)).round_dp(2))
}

fn wilder_rsi14(closes: &[Decimal]) -> Option<Decimal> {
    const PERIOD: usize = 14;
    if closes.len() <= PERIOD {
        return None;
    }

    let mut gains = Vec::with_capacity(closes.len() - 1);
    let mut losses = Vec::with_capacity(closes.len() - 1);
    for pair in closes.windows(2) {
        let diff = pair[1] - pair[0];
        if diff > Decimal::ZERO {
            gains.push(diff);
            losses.push(Decimal::ZERO);
        } else {
            gains.push(Decimal::ZERO);
            losses.push(-diff);
        }
    }

    let p_dec = Decimal::from(PERIOD as u64);
    let mut avg_gain: Decimal = gains[..PERIOD].iter().copied().sum::<Decimal>() / p_dec;
    let mut avg_loss: Decimal = losses[..PERIOD].iter().copied().sum::<Decimal>() / p_dec;

    let prev_weight = Decimal::from((PERIOD - 1) as u64);
    for i in PERIOD..gains.len() {
        avg_gain = (avg_gain * prev_weight + gains[i]) / p_dec;
        avg_loss = (avg_loss * prev_weight + losses[i]) / p_dec;
    }

    if avg_loss == Decimal::ZERO {
        return Some(if avg_gain == Decimal::ZERO {
            dec!(50.00)
        } else {
            dec!(100.00)
        });
    }

    let rs = avg_gain / avg_loss;
    let rsi = dec!(100) - (dec!(100) / (Decimal::ONE + rs));
    Some(rsi.round_dp(2))
}

fn annualized_vol_20d(closes: &[Decimal]) -> Option<Decimal> {
    if closes.len() < 21 {
        return None;
    }
    let recent = &closes[closes.len() - 21..];
    let mut returns = Vec::with_capacity(20);
    for pair in recent.windows(2) {
        let prev = pair[0].to_f64()?;
        let curr = pair[1].to_f64()?;
        if prev <= 0.0 || !prev.is_finite() || !curr.is_finite() {
            return None;
        }
        returns.push((curr - prev) / prev);
    }

    let n = returns.len() as f64;
    let mean = returns.iter().sum::<f64>() / n;
    let var = returns
        .iter()
        .map(|r| {
            let d = r - mean;
            d * d
        })
        .sum::<f64>()
        / (n - 1.0);
    let ann_vol_pct = var.sqrt() * 252.0_f64.sqrt() * 100.0;
    Decimal::from_f64_retain(ann_vol_pct).map(|d| d.round_dp(2))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn make_bars(closes: &[i64]) -> Vec<OhlcBar> {
        closes
            .iter()
            .enumerate()
            .map(|(i, &c)| {
                let c_dec = Decimal::from(c);
                OhlcBar {
                    timestamp: format!("2026-01-{:02}T00:00:00Z", (i % 28) + 1),
                    open: c_dec,
                    high: c_dec + dec!(2),
                    low: (c_dec - dec!(2)).max(Decimal::ONE),
                    close: c_dec,
                    volume: dec!(10000),
                }
            })
            .collect()
    }

    #[test]
    fn computes_ma20_rsi14_and_drawdown() {
        let mut closes: Vec<i64> = (100..=124).collect();
        closes.push(120); // modest pullback from high 126 (124+2)
        let bars = make_bars(&closes);

        let summary = compute_technicals("TEST", &bars).expect("summary");
        assert_eq!(summary.bars_count, 26);
        assert!(summary.ma20.is_some());
        assert!(summary.ma60.is_none());
        let rsi = summary.rsi14.expect("rsi14");
        assert!(rsi > dec!(50) && rsi <= dec!(100));
        assert!(summary.drawdown_from_high_pct < Decimal::ZERO);
        assert!(summary.volatility_20d_pct.is_some());
    }
}
