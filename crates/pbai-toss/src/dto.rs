use std::str::FromStr;

use pbai_core::Currency;
use rust_decimal::Decimal;
use serde::{Deserialize, Deserializer};

/// Standard Toss Securities Open API response envelope.
#[derive(Debug, Deserialize)]
pub struct ApiEnvelope<T> {
    pub result: T,
}

/// OAuth 2.0 token response (`POST /oauth2/token`).
#[derive(Debug, Deserialize)]
pub struct TokenResponse {
    pub access_token: String,
    #[serde(default)]
    pub token_type: Option<String>,
    #[serde(default = "default_expires_in")]
    pub expires_in: i64,
}

fn default_expires_in() -> i64 {
    86400
}

/// Account metadata (`GET /api/v1/accounts`).
#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AccountInfo {
    pub account_no: String,
    pub account_seq: i64,
    #[serde(default)]
    pub account_type: String,
}

/// Currency-split total amount (`{"krw": "...", "usd": "..."}`) returned by `/api/v1/holdings`.
#[derive(Debug, Clone, Default, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CurrencySplitAmount {
    #[serde(default, deserialize_with = "de_opt_decimal")]
    pub krw: Option<Decimal>,
    #[serde(default, deserialize_with = "de_opt_decimal")]
    pub usd: Option<Decimal>,
}

#[derive(Debug, Clone, Default, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct OverviewMarketValue {
    #[serde(default)]
    pub amount: CurrencySplitAmount,
    #[serde(default)]
    pub amount_after_cost: CurrencySplitAmount,
}

#[derive(Debug, Clone, Default, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct OverviewProfitLoss {
    #[serde(default)]
    pub amount: CurrencySplitAmount,
    #[serde(default)]
    pub amount_after_cost: CurrencySplitAmount,
    #[serde(default, deserialize_with = "de_opt_decimal")]
    pub rate: Option<Decimal>,
    #[serde(default, deserialize_with = "de_opt_decimal")]
    pub rate_after_cost: Option<Decimal>,
}

/// Official `HoldingsOverview` response (`GET /api/v1/holdings`).
#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct HoldingsResponse {
    #[serde(default)]
    pub total_purchase_amount: CurrencySplitAmount,
    #[serde(default)]
    pub market_value: OverviewMarketValue,
    #[serde(default)]
    pub profit_loss: OverviewProfitLoss,
    #[serde(default)]
    pub items: Vec<HoldingItemDto>,
}

#[derive(Debug, Clone, Default, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ItemMarketValue {
    #[serde(default, deserialize_with = "de_opt_decimal")]
    pub purchase_amount: Option<Decimal>,
    #[serde(deserialize_with = "de_decimal")]
    pub amount: Decimal,
    #[serde(default, deserialize_with = "de_opt_decimal")]
    pub amount_after_cost: Option<Decimal>,
}

#[derive(Debug, Clone, Default, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ItemProfitLoss {
    #[serde(deserialize_with = "de_decimal")]
    pub amount: Decimal,
    #[serde(default, deserialize_with = "de_opt_decimal")]
    pub amount_after_cost: Option<Decimal>,
    /// Decimal return ratio from Toss Open API (e.g. `"0.1077"` = 10.77%).
    #[serde(deserialize_with = "de_decimal")]
    pub rate: Decimal,
    #[serde(default, deserialize_with = "de_opt_decimal")]
    pub rate_after_cost: Option<Decimal>,
}

/// Official `HoldingsItem` entry inside `GET /api/v1/holdings`.
#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct HoldingItemDto {
    pub symbol: String,
    pub name: String,
    #[serde(default)]
    pub market_country: Option<String>,
    #[serde(default)]
    pub currency: Option<String>,
    #[serde(deserialize_with = "de_decimal")]
    pub quantity: Decimal,
    #[serde(deserialize_with = "de_decimal")]
    pub average_purchase_price: Decimal,
    #[serde(deserialize_with = "de_decimal")]
    pub last_price: Decimal,
    pub market_value: ItemMarketValue,
    pub profit_loss: ItemProfitLoss,
}

impl HoldingItemDto {
    /// Resolves trading currency from explicit API field (`currency`, `marketCountry`)
    /// or falls back to symbol format heuristic.
    pub fn resolved_currency(&self) -> Currency {
        if let Some(c) = self.currency.as_deref() {
            if c.eq_ignore_ascii_case("USD") {
                return Currency::Usd;
            }
            if c.eq_ignore_ascii_case("KRW") {
                return Currency::Krw;
            }
        }
        if let Some(m) = self.market_country.as_deref() {
            if m.eq_ignore_ascii_case("US") {
                return Currency::Usd;
            }
            if m.eq_ignore_ascii_case("KR") {
                return Currency::Krw;
            }
        }
        let s = self.symbol.trim();
        if s.len() == 6 && s.chars().all(|c| c.is_ascii_digit()) {
            Currency::Krw
        } else {
            Currency::Usd
        }
    }
}

/// Cash buying power response (`GET /api/v1/buying-power`).
#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct BuyingPowerDto {
    #[serde(default)]
    pub currency: Option<String>,
    /// Required: a response without it is a lookup failure, not a zero balance.
    #[serde(deserialize_with = "de_decimal")]
    pub cash_buying_power: Decimal,
}

/// Official `ExchangeRateResponse` (`GET /api/v1/exchange-rate`).
#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ExchangeRateDto {
    pub base_currency: String,
    pub quote_currency: String,
    #[serde(deserialize_with = "de_decimal")]
    pub rate: Decimal,
    #[serde(default, deserialize_with = "de_opt_decimal")]
    pub mid_rate: Option<Decimal>,
}

/// Official `CandlePageResponse` (`GET /api/v1/candles`).
#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CandlePageDto {
    #[serde(default)]
    pub candles: Vec<CandleDto>,
    #[serde(default)]
    pub next_before: Option<String>,
}

/// Official `Candle` DTO (`GET /api/v1/candles`).
#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CandleDto {
    pub timestamp: String,
    #[serde(alias = "open", deserialize_with = "de_decimal")]
    pub open_price: Decimal,
    #[serde(alias = "high", deserialize_with = "de_decimal")]
    pub high_price: Decimal,
    #[serde(alias = "low", deserialize_with = "de_decimal")]
    pub low_price: Decimal,
    #[serde(alias = "close", deserialize_with = "de_decimal")]
    pub close_price: Decimal,
    #[serde(default, deserialize_with = "de_opt_decimal")]
    pub volume: Option<Decimal>,
    #[serde(default)]
    pub currency: Option<String>,
}

/// Lowest USD/KRW rate accepted as a real quote.
///
/// USD/KRW has traded roughly between 700 and 2,000 since the won floated in 1997 (about 1,960 at
/// the December 1997 peak, about 900 in 2007). 500..=5000 leaves wide room either way while still
/// rejecting the inverted KRW/USD quote (about 0.0007) and most other pairs read by mistake
/// (USD/JPY about 150, EUR/USD about 1.1). Pairs that happen to fall inside the range, such as
/// JPY(100)/KRW about 900, are caught by the pair check instead.
pub const USD_KRW_PLAUSIBLE_MIN: Decimal = Decimal::from_parts(500, 0, 0, false, 0);
/// Highest USD/KRW rate accepted as a real quote (see [`USD_KRW_PLAUSIBLE_MIN`]).
pub const USD_KRW_PLAUSIBLE_MAX: Decimal = Decimal::from_parts(5000, 0, 0, false, 0);

/// Keys that name the two currencies of a quote, as (base, quote).
const PAIR_KEYS: [(&str, &str); 2] = [("baseCurrency", "quoteCurrency"), ("base", "quote")];

/// Extracts the USD/KRW rate from `/api/v1/exchange-rate` (prefers `midRate`, then `rate`, ...).
///
/// At every depth, an object that names its currency pair is used (and searched further) only
/// when the pair is USD/KRW, compared case-insensitively. The value finally found, with or without
/// pair information, must lie in `USD_KRW_PLAUSIBLE_MIN..=USD_KRW_PLAUSIBLE_MAX`. Anything else
/// returns `None`, which the caller turns into a marked fallback rate.
pub fn extract_usd_krw_rate(value: &serde_json::Value) -> Option<Decimal> {
    let target = value.get("result").unwrap_or(value);
    find_rate_in_value(target)
        .filter(|rate| (USD_KRW_PLAUSIBLE_MIN..=USD_KRW_PLAUSIBLE_MAX).contains(rate))
}

/// `Some(true)` for a USD/KRW pair, `Some(false)` for any other named pair, `None` when the object
/// names no pair. Pair-checking was adapted from the Mac experiment patch (flow.patch) and extended
/// to every depth and to `base`/`quote` keys.
fn names_usd_krw_pair(map: &serde_json::Map<String, serde_json::Value>) -> Option<bool> {
    let matches = |v: Option<&serde_json::Value>, want: &str| match v {
        None => true,
        Some(serde_json::Value::String(s)) => s.trim().eq_ignore_ascii_case(want),
        Some(_) => false,
    };
    let mut named = false;
    for (base_key, quote_key) in PAIR_KEYS {
        let (base, quote) = (map.get(base_key), map.get(quote_key));
        if base.is_none() && quote.is_none() {
            continue;
        }
        named = true;
        if !matches(base, "USD") || !matches(quote, "KRW") {
            return Some(false);
        }
    }
    named.then_some(true)
}

fn find_rate_in_value(val: &serde_json::Value) -> Option<Decimal> {
    match val {
        serde_json::Value::Object(map) => {
            if names_usd_krw_pair(map) == Some(false) {
                return None;
            }
            for key in ["midRate", "rate", "baseRate", "exchangeRate", "usdKrw", "price"] {
                if let Some(v) = map.get(key) {
                    if let Some(d) = parse_json_decimal(v) {
                        if d > Decimal::ZERO {
                            return Some(d);
                        }
                    }
                }
            }
            for key in ["items", "rates", "data"] {
                if let Some(v) = map.get(key) {
                    if let Some(d) = find_rate_in_value(v) {
                        return Some(d);
                    }
                }
            }
            None
        }
        serde_json::Value::Array(arr) => arr.iter().find_map(find_rate_in_value),
        _ => None,
    }
}

fn parse_json_decimal(v: &serde_json::Value) -> Option<Decimal> {
    match v {
        serde_json::Value::String(s) => Decimal::from_str(s.trim()).ok(),
        serde_json::Value::Number(n) => Decimal::from_str(&n.to_string()).ok(),
        _ => None,
    }
}

/// Deserializes a `Decimal` from either a JSON string or JSON number.
pub fn de_decimal<'de, D>(deserializer: D) -> Result<Decimal, D::Error>
where
    D: Deserializer<'de>,
{
    let val = serde_json::Value::deserialize(deserializer)?;
    parse_json_decimal(&val).ok_or_else(|| {
        serde::de::Error::custom(format!("invalid decimal representation: {val}"))
    })
}

/// Deserializes an `Option<Decimal>` from null, JSON string, or JSON number.
pub fn de_opt_decimal<'de, D>(deserializer: D) -> Result<Option<Decimal>, D::Error>
where
    D: Deserializer<'de>,
{
    let val = Option::<serde_json::Value>::deserialize(deserializer)?;
    match val {
        None | Some(serde_json::Value::Null) => Ok(None),
        Some(v) => parse_json_decimal(&v)
            .map(Some)
            .ok_or_else(|| serde::de::Error::custom(format!("invalid decimal: {v}"))),
    }
}

#[cfg(test)]
mod tests {
    use rust_decimal::dec;

    use super::*;

    // Adapted from the Mac experiment patch (flow.patch, 2026-12-18).
    #[test]
    fn missing_cash_field_is_an_error_not_zero() {
        assert!(serde_json::from_str::<BuyingPowerDto>("{}").is_err());
        assert_eq!(
            serde_json::from_str::<BuyingPowerDto>(r#"{"cashBuyingPower":"0"}"#)
                .unwrap()
                .cash_buying_power,
            Decimal::ZERO
        );
    }

    #[test]
    fn plausible_range_constants_are_500_and_5000() {
        assert_eq!(USD_KRW_PLAUSIBLE_MIN, dec!(500));
        assert_eq!(USD_KRW_PLAUSIBLE_MAX, dec!(5000));
    }

    #[test]
    fn pair_is_checked_at_every_depth_and_values_must_be_plausible() {
        // The three inputs reproduced by the review: all must be rejected.
        for bad in [
            serde_json::json!({"result":{"items":[{"baseCurrency":"KRW","quoteCurrency":"USD","rate":0.00072}]}}),
            serde_json::json!({"items":[{"base":"USD","quote":"JPY","rate":150}]}),
            serde_json::json!({"rate":0.00072}),
        ] {
            assert_eq!(extract_usd_krw_rate(&bad), None, "{bad}");
        }
        // A wrong pair inside a list does not hide a correct one next to it.
        assert_eq!(
            extract_usd_krw_rate(&serde_json::json!({"result":{"items":[
                {"baseCurrency":"KRW","quoteCurrency":"USD","rate":0.00072},
                {"baseCurrency":"USD","quoteCurrency":"KRW","rate":"1452.3"}
            ]}})),
            Some(dec!(1452.3))
        );
        // Lower-case pair names are accepted.
        assert_eq!(
            extract_usd_krw_rate(&serde_json::json!({
                "result": {"baseCurrency":"usd","quoteCurrency":"krw","rate":"1390"}
            })),
            Some(dec!(1390))
        );
        // No pair information but a plausible value is accepted.
        assert_eq!(
            extract_usd_krw_rate(&serde_json::json!({"rate":1450})),
            Some(dec!(1450))
        );
        // Out of range on either side.
        assert_eq!(extract_usd_krw_rate(&serde_json::json!({"rate":499.99})), None);
        assert_eq!(extract_usd_krw_rate(&serde_json::json!({"rate":5000.01})), None);
        assert_eq!(extract_usd_krw_rate(&serde_json::json!({"rate":5000})), Some(dec!(5000)));
    }

    #[test]
    fn reversed_fx_pair_is_rejected() {
        assert!(extract_usd_krw_rate(&serde_json::json!({
            "baseCurrency": "KRW", "quoteCurrency": "USD", "rate": 0.001
        }))
        .is_none());
        assert!(extract_usd_krw_rate(&serde_json::json!({
            "result": { "baseCurrency": "USD", "quoteCurrency": "JPY", "rate": "150" }
        }))
        .is_none());
    }

    #[test]
    fn parses_official_toss_holdings_overview_schema() {
        let json = r#"{
            "result": {
                "totalPurchaseAmount": { "krw": "6500000", "usd": "1553" },
                "marketValue": {
                    "amount": { "krw": "7200000", "usd": "1785" },
                    "amountAfterCost": { "krw": "7050000", "usd": "1771.43" }
                },
                "profitLoss": {
                    "amount": { "krw": "700000", "usd": "232" },
                    "amountAfterCost": { "krw": "550000", "usd": "218.43" },
                    "rate": "0.1179",
                    "rateAfterCost": "0.0983"
                },
                "dailyProfitLoss": {
                    "amount": { "krw": "100000", "usd": "25" },
                    "rate": "0.0141"
                },
                "items": [
                    {
                        "symbol": "005930",
                        "name": "삼성전자",
                        "marketCountry": "KR",
                        "currency": "KRW",
                        "quantity": "100",
                        "lastPrice": "72000",
                        "averagePurchasePrice": "65000",
                        "marketValue": {
                            "purchaseAmount": "6500000",
                            "amount": "7200000",
                            "amountAfterCost": "7050000"
                        },
                        "profitLoss": {
                            "amount": "700000",
                            "amountAfterCost": "550000",
                            "rate": "0.1077",
                            "rateAfterCost": "0.0846"
                        }
                    },
                    {
                        "symbol": "AAPL",
                        "name": "Apple Inc.",
                        "marketCountry": "US",
                        "currency": "USD",
                        "quantity": "10",
                        "lastPrice": "178.5",
                        "averagePurchasePrice": "155.3",
                        "marketValue": {
                            "purchaseAmount": "1553",
                            "amount": "1785",
                            "amountAfterCost": "1771.43"
                        },
                        "profitLoss": {
                            "amount": "232",
                            "amountAfterCost": "218.43",
                            "rate": "0.1494",
                            "rateAfterCost": "0.1406"
                        }
                    }
                ]
            }
        }"#;

        let env: ApiEnvelope<HoldingsResponse> = serde_json::from_str(json).expect("parse holdings");
        assert_eq!(env.result.total_purchase_amount.krw, Some(dec!(6500000)));
        assert_eq!(env.result.market_value.amount.usd, Some(dec!(1785)));
        assert_eq!(env.result.items.len(), 2);
        assert_eq!(env.result.items[0].resolved_currency(), Currency::Krw);
        assert_eq!(env.result.items[0].market_value.amount, dec!(7200000));
        assert_eq!(env.result.items[0].profit_loss.rate, dec!(0.1077));
        assert_eq!(env.result.items[1].resolved_currency(), Currency::Usd);
    }

    #[test]
    fn parses_official_exchange_rate_and_candles() {
        let fx_json: serde_json::Value = serde_json::from_str(
            r#"{
                "result": {
                    "baseCurrency": "USD",
                    "quoteCurrency": "KRW",
                    "rate": "1380.5",
                    "midRate": "1375",
                    "basisPoint": "40",
                    "rateChangeType": "UP"
                }
            }"#,
        )
        .unwrap();
        assert_eq!(extract_usd_krw_rate(&fx_json), Some(dec!(1375)));

        let candle_json = r#"{
            "result": {
                "candles": [
                    {
                        "timestamp": "2026-03-25T00:00:00+09:00",
                        "openPrice": "71600",
                        "highPrice": "72300",
                        "lowPrice": "71500",
                        "closePrice": "72000",
                        "volume": "3521000",
                        "currency": "KRW"
                    }
                ],
                "nextBefore": null
            }
        }"#;
        let page: ApiEnvelope<CandlePageDto> = serde_json::from_str(candle_json).unwrap();
        assert_eq!(page.result.candles.len(), 1);
        assert_eq!(page.result.candles[0].close_price, dec!(72000));
    }
}
