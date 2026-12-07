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

/// Holdings response (`GET /api/v1/holdings`).
#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct HoldingsResponse {
    #[serde(default, deserialize_with = "de_opt_decimal")]
    pub total_evaluation_amount: Option<Decimal>,
    #[serde(default, deserialize_with = "de_opt_decimal")]
    pub total_purchase_amount: Option<Decimal>,
    #[serde(default, deserialize_with = "de_opt_decimal")]
    pub total_profit_loss: Option<Decimal>,
    #[serde(default, deserialize_with = "de_opt_decimal")]
    pub total_profit_loss_rate: Option<Decimal>,
    #[serde(default)]
    pub items: Vec<HoldingItemDto>,
}

/// Single holding entry inside `GET /api/v1/holdings`.
#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct HoldingItemDto {
    pub symbol: String,
    pub name: String,
    #[serde(deserialize_with = "de_decimal")]
    pub quantity: Decimal,
    #[serde(deserialize_with = "de_decimal")]
    pub average_purchase_price: Decimal,
    #[serde(deserialize_with = "de_decimal")]
    pub last_price: Decimal,
    #[serde(deserialize_with = "de_decimal")]
    pub evaluation_amount: Decimal,
    #[serde(deserialize_with = "de_decimal")]
    pub profit_loss: Decimal,
    #[serde(deserialize_with = "de_decimal")]
    pub profit_loss_rate: Decimal,
    #[serde(default)]
    pub currency: Option<String>,
    #[serde(default)]
    pub market: Option<String>,
}

impl HoldingItemDto {
    /// Resolves trading currency from explicit API field or falls back to symbol format heuristic.
    pub fn resolved_currency(&self) -> Currency {
        if let Some(c) = self.currency.as_deref() {
            if c.eq_ignore_ascii_case("USD") {
                return Currency::Usd;
            }
            if c.eq_ignore_ascii_case("KRW") {
                return Currency::Krw;
            }
        }
        if let Some(m) = self.market.as_deref() {
            let up = m.to_uppercase();
            if up.contains("US") || up.contains("NAS") || up.contains("NYS") || up.contains("AMS")
            {
                return Currency::Usd;
            }
            if up.contains("KR") || up.contains("KOSPI") || up.contains("KOSDAQ") {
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
    #[serde(default, deserialize_with = "de_decimal")]
    pub cash_buying_power: Decimal,
}

/// OHLCV candle DTO (`GET /api/v1/candles`).
#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CandleDto {
    #[serde(default)]
    pub timestamp: Option<String>,
    #[serde(default, alias = "dt")]
    pub date: Option<String>,
    #[serde(deserialize_with = "de_decimal")]
    pub open: Decimal,
    #[serde(deserialize_with = "de_decimal")]
    pub high: Decimal,
    #[serde(deserialize_with = "de_decimal")]
    pub low: Decimal,
    #[serde(deserialize_with = "de_decimal")]
    pub close: Decimal,
    #[serde(default, deserialize_with = "de_opt_decimal")]
    pub volume: Option<Decimal>,
}

/// Attempts to extract a USD/KRW rate from flexible `GET /api/v1/exchange-rate` response shapes.
pub fn extract_usd_krw_rate(value: &serde_json::Value) -> Option<Decimal> {
    let target = value.get("result").unwrap_or(value);
    if let Some(rate) = find_rate_in_value(target) {
        return Some(rate);
    }
    None
}

fn find_rate_in_value(val: &serde_json::Value) -> Option<Decimal> {
    match val {
        serde_json::Value::Object(map) => {
            for key in ["rate", "baseRate", "exchangeRate", "usdKrw", "price"] {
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
        serde_json::Value::Array(arr) => {
            for item in arr {
                let is_usd = item
                    .get("currency")
                    .or_else(|| item.get("baseCurrency"))
                    .or_else(|| item.get("symbol"))
                    .and_then(|v| v.as_str())
                    .map(|s| s.to_uppercase().contains("USD"))
                    .unwrap_or(false);
                if is_usd {
                    if let Some(d) = find_rate_in_value(item) {
                        return Some(d);
                    }
                }
            }
            arr.iter().find_map(find_rate_in_value)
        }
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

    #[test]
    fn parses_string_and_number_decimals_in_holdings() {
        let json = r#"{
            "result": {
                "totalEvaluationAmount": "1500000",
                "totalPurchaseAmount": 1400000,
                "totalProfitLoss": "100000",
                "totalProfitLossRate": "7.14",
                "items": [
                    {
                        "symbol": "005930",
                        "name": "삼성전자",
                        "quantity": "10",
                        "averagePurchasePrice": "70000",
                        "lastPrice": 75000,
                        "evaluationAmount": "750000",
                        "profitLoss": "50000",
                        "profitLossRate": "7.14"
                    },
                    {
                        "symbol": "NVDA",
                        "name": "NVIDIA",
                        "quantity": "5",
                        "averagePurchasePrice": "120.5",
                        "lastPrice": "135.0",
                        "evaluationAmount": "675.0",
                        "profitLoss": "72.5",
                        "profitLossRate": "12.03"
                    }
                ]
            }
        }"#;

        let env: ApiEnvelope<HoldingsResponse> = serde_json::from_str(json).expect("parse holdings");
        assert_eq!(env.result.total_evaluation_amount, Some(dec!(1500000)));
        assert_eq!(env.result.total_purchase_amount, Some(dec!(1400000)));
        assert_eq!(env.result.items.len(), 2);
        assert_eq!(env.result.items[0].resolved_currency(), Currency::Krw);
        assert_eq!(env.result.items[1].resolved_currency(), Currency::Usd);
    }

    #[test]
    fn extracts_exchange_rate_from_flexible_payloads() {
        let obj: serde_json::Value =
            serde_json::from_str(r#"{"result":{"currency":"USD","baseRate":"1412.50"}}"#).unwrap();
        assert_eq!(extract_usd_krw_rate(&obj), Some(dec!(1412.50)));

        let arr: serde_json::Value = serde_json::from_str(
            r#"{"result":[{"currency":"JPY","rate":"9.1"},{"currency":"USD","rate":"1420.10"}]}"#,
        )
        .unwrap();
        assert_eq!(extract_usd_krw_rate(&arr), Some(dec!(1420.10)));
    }
}
