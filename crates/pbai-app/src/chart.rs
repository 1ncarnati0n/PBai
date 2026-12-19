use std::collections::BTreeMap;

use chrono::{DateTime, NaiveDate, Utc};
use pbai_core::OhlcBar;
use pbai_toss::CandleDto;
use rust_decimal::prelude::ToPrimitive;
use rust_decimal::Decimal;

/// Smallest and largest UTC epoch seconds a candle may carry. These are the bounds of
/// `jiff::Timestamp` (MIN = -009999-01-02T01:59:59Z, MAX = 9999-12-30T22:00:00Z), which the GPUI
/// version used via `Timestamp::from_second` to drop out-of-range times. Kept as constants so
/// the app needs no jiff dependency; values were checked by calendar arithmetic, not against the
/// jiff source.
pub const MIN_CANDLE_SECS: i64 = -377_705_023_201;
pub const MAX_CANDLE_SECS: i64 = 253_402_207_200;

/// One drawable daily bar: UTC epoch seconds and finite `f64` prices with `low <= open, close <= high`.
///
/// Framework-neutral stand-in for the GPUI-era `ely_gpui_component::finance::Candle`;
/// the Rune chart layer reads this type.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Candle {
    pub time: i64,
    pub open: f64,
    pub high: f64,
    pub low: f64,
    pub close: f64,
    pub volume: f64,
}

/// Converts Toss `CandleDto` slices (which may arrive newest-first) into:
/// 1) Strictly oldest-first deduplicated [`Candle`] values safe to draw
/// 2) Matching `pbai_core::OhlcBar` values for deterministic Rust technical indicator calculation.
pub fn convert_candles(dtos: &[CandleDto]) -> (Vec<Candle>, Vec<OhlcBar>) {
    let mut keyed: BTreeMap<i64, (Candle, OhlcBar)> = BTreeMap::new();

    for dto in dtos {
        let Some(secs) = parse_timestamp_secs(&dto.timestamp) else {
            continue;
        };

        if !secs_in_range(secs) {
            continue;
        }

        let Some(open) = dto.open_price.to_f64().filter(|v| v.is_finite()) else {
            continue;
        };
        let Some(close) = dto.close_price.to_f64().filter(|v| v.is_finite()) else {
            continue;
        };
        let raw_high = dto.high_price.to_f64().filter(|v| v.is_finite()).unwrap_or(open.max(close));
        let raw_low = dto.low_price.to_f64().filter(|v| v.is_finite()).unwrap_or(open.min(close));
        let high = raw_high.max(open).max(close);
        let low = raw_low.min(open).min(close);
        let volume = dto
            .volume
            .and_then(|v| v.to_f64())
            .filter(|v| v.is_finite())
            .unwrap_or(0.0)
            .max(0.0);

        let candle = Candle { time: secs, open, high, low, close, volume };
        let bar = OhlcBar {
            timestamp: dto.timestamp.clone(),
            open: dto.open_price,
            high: dto.high_price.max(dto.open_price.max(dto.close_price)),
            low: dto.low_price.min(dto.open_price.min(dto.close_price)),
            close: dto.close_price,
            volume: dto.volume.unwrap_or(Decimal::ZERO).max(Decimal::ZERO),
        };

        keyed.insert(secs, (candle, bar));
    }

    let mut candles = Vec::with_capacity(keyed.len());
    let mut bars = Vec::with_capacity(keyed.len());
    for (_, (c, b)) in keyed {
        candles.push(c);
        bars.push(b);
    }
    (candles, bars)
}

fn secs_in_range(secs: i64) -> bool {
    (MIN_CANDLE_SECS..=MAX_CANDLE_SECS).contains(&secs)
}

fn parse_timestamp_secs(raw: &str) -> Option<i64> {
    let trimmed = raw.trim();
    if let Ok(dt) = DateTime::parse_from_rfc3339(trimmed) {
        return Some(dt.timestamp());
    }
    if trimmed.len() >= 10 {
        if let Ok(d) = NaiveDate::parse_from_str(&trimmed[..10], "%Y-%m-%d") {
            let dt = d.and_hms_opt(0, 0, 0)?;
            return Some(DateTime::<Utc>::from_naive_utc_and_offset(dt, Utc).timestamp());
        }
    }
    None
}

#[cfg(test)]
mod tests {
    use rust_decimal::dec;

    use super::*;

    #[test]
    fn sorts_oldest_first_deduplicates_and_clamps_ohlc() {
        let dtos = vec![
            CandleDto {
                timestamp: "2026-12-03T00:00:00+09:00".to_string(),
                open_price: dec!(105),
                high_price: dec!(102), // intentionally inconsistent high < open
                low_price: dec!(106),  // intentionally inconsistent low > open
                close_price: dec!(108),
                volume: Some(dec!(2000)),
                currency: Some("KRW".to_string()),
            },
            CandleDto {
                timestamp: "2026-12-02T00:00:00+09:00".to_string(),
                open_price: dec!(100),
                high_price: dec!(106),
                low_price: dec!(99),
                close_price: dec!(105),
                volume: Some(dec!(1500)),
                currency: Some("KRW".to_string()),
            },
            // duplicate timestamp
            CandleDto {
                timestamp: "2026-12-02T00:00:00+09:00".to_string(),
                open_price: dec!(100),
                high_price: dec!(106),
                low_price: dec!(99),
                close_price: dec!(105),
                volume: Some(dec!(1500)),
                currency: Some("KRW".to_string()),
            },
        ];

        let (candles, bars) = convert_candles(&dtos);
        assert_eq!(candles.len(), 2);
        assert_eq!(bars.len(), 2);
        assert!(candles[0].time < candles[1].time);
        assert!(candles[1].high >= candles[1].open.max(candles[1].close));
        assert!(candles[1].low <= candles[1].open.min(candles[1].close));
    }

    fn dto_at(timestamp: &str) -> CandleDto {
        CandleDto {
            timestamp: timestamp.to_string(),
            open_price: dec!(1),
            high_price: dec!(1),
            low_price: dec!(1),
            close_price: dec!(1),
            volume: None,
            currency: None,
        }
    }

    #[test]
    fn drops_timestamps_outside_jiff_range_and_keeps_values_just_inside() {
        // The string parser only yields years 0000..=9999, so the lower bound is reachable
        // only through the helper; the upper bound is reachable end to end.
        assert!(secs_in_range(MIN_CANDLE_SECS));
        assert!(!secs_in_range(MIN_CANDLE_SECS - 1));
        assert!(secs_in_range(MAX_CANDLE_SECS));
        assert!(!secs_in_range(MAX_CANDLE_SECS + 1));
        assert!(!secs_in_range(i64::MIN) && !secs_in_range(i64::MAX));

        // MAX is 9999-12-30T22:00:00Z; one second later is dropped, and so is the last day of 9999.
        let (out, _) = convert_candles(&[
            dto_at("9999-12-30T22:00:00Z"),
            dto_at("9999-12-30T22:00:01Z"),
            dto_at("9999-12-31T00:00:00Z"),
        ]);
        assert_eq!(out.iter().map(|c| c.time).collect::<Vec<_>>(), vec![MAX_CANDLE_SECS]);
    }
}
