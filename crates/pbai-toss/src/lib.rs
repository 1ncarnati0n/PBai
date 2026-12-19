//! Strictly Read-Only Toss Securities Open API client + Mock provider.
//!
//! No order-placement, modification, or cancellation endpoints are implemented here.

pub mod dto;

use std::sync::Arc;
use std::time::Duration;

use async_trait::async_trait;
use chrono::{DateTime, Duration as ChronoDuration, Utc};
use pbai_core::{
    classify_holding, AssetClassificationOverride, CashBalance, ConfigError, Currency, DataSource,
    FxRate, Holding, PortfolioSnapshot, TossConfig,
};
use reqwest::{Client, Method, StatusCode};
use rust_decimal::{dec, Decimal};
use secrecy::ExposeSecret;
use thiserror::Error;
use tokio::sync::{Mutex, RwLock};
use tokio::time::Instant;
use tracing::warn;
use uuid::Uuid;

pub use dto::{
    AccountInfo, ApiEnvelope, BuyingPowerDto, CandleDto, CandlePageDto, CurrencySplitAmount,
    ExchangeRateDto, HoldingItemDto, HoldingsResponse, ItemMarketValue, ItemProfitLoss,
    TokenResponse,
};

#[derive(Debug, Error)]
pub enum TossError {
    #[error("설정 오류: {0}")]
    Config(#[from] ConfigError),
    #[error("HTTP 통신 오류: {0}")]
    Http(#[from] reqwest::Error),
    #[error("토스증권 API 접근 거부 (403): WTS Open API 설정에 현재 공인 IP가 등록되어 있는지 확인하세요 ({0})")]
    ForbiddenIpOrScope(String),
    #[error("토스증권 API 인증 실패 (401): {0}")]
    Unauthorized(String),
    #[error("토스증권 API 호출 실패 (status={status}): {body}")]
    Api { status: u16, body: String },
    #[error("JSON 파싱 오류: {0}")]
    Parse(String),
    #[error("사용 가능한 토스증권 계좌를 찾을 수 없습니다")]
    NoAccountFound,
}

/// Abstract Read-Only data provider implemented by both `LiveTossClient` and `MockTossClient`.
#[async_trait]
pub trait TossDataProvider: Send + Sync {
    async fn list_accounts(&self) -> Result<Vec<AccountInfo>, TossError>;
    async fn fetch_portfolio_snapshot(
        &self,
        overrides: &[AssetClassificationOverride],
    ) -> Result<PortfolioSnapshot, TossError>;
    /// The rate and where it came from; a substituted default is marked `ConfigFallback`.
    async fn get_exchange_rate_usd_krw(&self) -> Result<FxRate, TossError>;
    async fn get_candles(&self, symbol: &str, count: usize) -> Result<Vec<CandleDto>, TossError>;
}

#[derive(Clone)]
struct CachedToken {
    access_token: String,
    expires_at: DateTime<Utc>,
}

/// Live Read-Only client for Toss Securities Open API (`https://openapi.tossinvest.com`).
pub struct LiveTossClient {
    config: TossConfig,
    http: Client,
    token_cache: Arc<RwLock<Option<CachedToken>>>,
    rate_gate: Arc<Mutex<Instant>>,
}

impl LiveTossClient {
    pub fn new(config: TossConfig) -> Result<Self, TossError> {
        config.require_credentials()?;
        let http = Client::builder()
            .timeout(Duration::from_secs(20))
            .build()?;

        Ok(Self {
            config,
            http,
            token_cache: Arc::new(RwLock::new(None)),
            rate_gate: Arc::new(Mutex::new(Instant::now() - Duration::from_secs(1))),
        })
    }

    async fn wait_rate_slot(&self) {
        let mut last = self.rate_gate.lock().await;
        let min_gap = Duration::from_millis(220);
        let elapsed = last.elapsed();
        if elapsed < min_gap {
            tokio::time::sleep(min_gap - elapsed).await;
        }
        *last = Instant::now();
    }

    async fn get_access_token(&self, force_refresh: bool) -> Result<String, TossError> {
        if !force_refresh {
            let guard = self.token_cache.read().await;
            if let Some(tok) = guard.as_ref() {
                if tok.expires_at - ChronoDuration::seconds(60) > Utc::now() {
                    return Ok(tok.access_token.clone());
                }
            }
        }

        let (client_id, client_secret) = self.config.require_credentials()?;
        let url = format!("{}/oauth2/token", self.config.base_url.trim_end_matches('/'));

        self.wait_rate_slot().await;
        let resp = self
            .http
            .post(&url)
            .form(&[
                ("grant_type", "client_credentials"),
                ("client_id", client_id),
                ("client_secret", client_secret.expose_secret()),
            ])
            .send()
            .await?;

        let status = resp.status();
        let body = resp.text().await?;
        if status == StatusCode::FORBIDDEN {
            return Err(TossError::ForbiddenIpOrScope(body));
        }
        if status == StatusCode::UNAUTHORIZED {
            return Err(TossError::Unauthorized(body));
        }
        if !status.is_success() {
            return Err(TossError::Api {
                status: status.as_u16(),
                body,
            });
        }

        let parsed: TokenResponse = serde_json::from_str(&body)
            .map_err(|e| TossError::Parse(format!("token response: {e} | {body}")))?;

        let cached = CachedToken {
            access_token: parsed.access_token.clone(),
            expires_at: Utc::now() + ChronoDuration::seconds(parsed.expires_in.max(120)),
        };
        let mut guard = self.token_cache.write().await;
        *guard = Some(cached);

        Ok(parsed.access_token)
    }

    async fn get_json_with_retry(
        &self,
        path: &str,
        account_seq: Option<i64>,
        query: &[(&str, &str)],
    ) -> Result<serde_json::Value, TossError> {
        let url = format!("{}{}", self.config.base_url.trim_end_matches('/'), path);
        let mut force_refresh = false;

        for attempt in 0..3 {
            let token = self.get_access_token(force_refresh).await?;
            force_refresh = false;

            self.wait_rate_slot().await;
            let mut req = self
                .http
                .request(Method::GET, &url)
                .bearer_auth(&token)
                .query(query);

            if let Some(seq) = account_seq {
                req = req.header("X-Tossinvest-Account", seq.to_string());
            }

            let resp = req.send().await?;
            let status = resp.status();
            let body = resp.text().await?;

            if status == StatusCode::UNAUTHORIZED && attempt == 0 {
                force_refresh = true;
                continue;
            }
            if status == StatusCode::TOO_MANY_REQUESTS && attempt < 2 {
                let backoff = Duration::from_millis(500 * (1 << attempt));
                tokio::time::sleep(backoff).await;
                continue;
            }
            if status == StatusCode::FORBIDDEN {
                return Err(TossError::ForbiddenIpOrScope(body));
            }
            if status == StatusCode::UNAUTHORIZED {
                return Err(TossError::Unauthorized(body));
            }
            if !status.is_success() {
                return Err(TossError::Api {
                    status: status.as_u16(),
                    body,
                });
            }

            let val: serde_json::Value = serde_json::from_str(&body)
                .map_err(|e| TossError::Parse(format!("{path}: {e}")))?;
            return Ok(val);
        }

        Err(TossError::Api {
            status: 429,
            body: "Rate limit retry exhausted".to_string(),
        })
    }

    async fn resolve_account(&self) -> Result<AccountInfo, TossError> {
        let accounts = self.list_accounts().await?;
        if let Some(target_seq) = self.config.account_seq {
            if let Some(found) = accounts.iter().find(|a| a.account_seq == target_seq) {
                return Ok(found.clone());
            }
            return Ok(AccountInfo {
                account_no: format!("SEQ-{target_seq}"),
                account_seq: target_seq,
                account_type: "BROKERAGE".to_string(),
            });
        }

        accounts
            .iter()
            .find(|a| a.account_type.eq_ignore_ascii_case("BROKERAGE"))
            .or_else(|| accounts.first())
            .cloned()
            .ok_or(TossError::NoAccountFound)
    }

    /// Fetched cash buying power, or `None` when the lookup failed (never a substitute zero).
    async fn fetch_buying_power(&self, account_seq: i64, currency: Currency) -> Option<Decimal> {
        let code = currency.to_string();
        let response = self
            .get_json_with_retry(
                "/api/v1/buying-power",
                Some(account_seq),
                &[("currency", code.as_str())],
            )
            .await;
        buying_power_from_response(response, currency)
    }
}

/// Turns one `/api/v1/buying-power` response into the fetched amount, or `None` when the call
/// failed, the body could not be parsed, `cashBuyingPower` was absent, or the response was for
/// another currency. A real zero balance comes back as `Some(0)`.
pub fn buying_power_from_response(
    response: Result<serde_json::Value, TossError>,
    currency: Currency,
) -> Option<Decimal> {
    let val = match response {
        Ok(val) => val,
        Err(e) => {
            warn!("buying-power({currency}) 조회 실패, 빠짐으로 둡니다: {e}");
            return None;
        }
    };
    let dto = match serde_json::from_value::<ApiEnvelope<BuyingPowerDto>>(val) {
        Ok(env) => env.result,
        Err(e) => {
            warn!("buying-power({currency}) 파싱 실패, 빠짐으로 둡니다: {e}");
            return None;
        }
    };
    if let Some(reported) = dto.currency.as_deref() {
        if !reported.trim().eq_ignore_ascii_case(&currency.to_string()) {
            warn!("buying-power({currency}) 응답 통화 불일치({reported}), 빠짐으로 둡니다");
            return None;
        }
    }
    Some(dto.cash_buying_power)
}

/// Turns one `/api/v1/exchange-rate` response into a fetched rate, or `default_rate` marked
/// `ConfigFallback` when the call failed or no positive USD/KRW rate could be read (including a
/// reversed KRW/USD pair).
pub fn fx_rate_from_response(
    response: Result<serde_json::Value, TossError>,
    default_rate: Decimal,
) -> FxRate {
    match response {
        Ok(val) => match dto::extract_usd_krw_rate(&val) {
            Some(rate) => FxRate::fetched(rate),
            None => {
                warn!(
                    "환율 응답에서 USD/KRW 값을 추출하지 못해 기본값({default_rate})을 대체값으로 표시해 사용합니다: {val}"
                );
                FxRate::fallback(default_rate)
            }
        },
        Err(e) => {
            warn!("환율 API 조회 실패({e}), 기본값({default_rate})을 대체값으로 표시해 사용합니다");
            FxRate::fallback(default_rate)
        }
    }
}

/// Cash entries for the currencies whose lookup succeeded; failed ones are left out (missing).
fn fetched_cash(results: [(Currency, Option<Decimal>); 2]) -> Vec<CashBalance> {
    results
        .into_iter()
        .filter_map(|(currency, value)| {
            value.map(|buying_power| CashBalance {
                currency,
                buying_power,
            })
        })
        .collect()
}

#[async_trait]
impl TossDataProvider for LiveTossClient {
    async fn list_accounts(&self) -> Result<Vec<AccountInfo>, TossError> {
        let val = self.get_json_with_retry("/api/v1/accounts", None, &[]).await?;
        let env: ApiEnvelope<Vec<AccountInfo>> = serde_json::from_value(val)
            .map_err(|e| TossError::Parse(format!("accounts: {e}")))?;
        Ok(env.result)
    }

    async fn fetch_portfolio_snapshot(
        &self,
        overrides: &[AssetClassificationOverride],
    ) -> Result<PortfolioSnapshot, TossError> {
        let account = self.resolve_account().await?;

        let holdings_val = self
            .get_json_with_retry("/api/v1/holdings", Some(account.account_seq), &[])
            .await?;
        let holdings_env: ApiEnvelope<HoldingsResponse> = serde_json::from_value(holdings_val)
            .map_err(|e| TossError::Parse(format!("holdings: {e}")))?;

        let krw_cash = self.fetch_buying_power(account.account_seq, Currency::Krw).await;
        let usd_cash = self.fetch_buying_power(account.account_seq, Currency::Usd).await;
        let fx = self.get_exchange_rate_usd_krw().await?;

        let holdings = holdings_env
            .result
            .items
            .into_iter()
            .map(|item| map_holding_dto(item, overrides))
            .collect();

        Ok(PortfolioSnapshot::new(
            Uuid::new_v4(),
            Utc::now(),
            account.account_seq,
            mask_account_no(&account.account_no),
            fx,
            holdings,
            fetched_cash([(Currency::Krw, krw_cash), (Currency::Usd, usd_cash)]),
        )
        .with_source(DataSource::Live))
    }

    async fn get_exchange_rate_usd_krw(&self) -> Result<FxRate, TossError> {
        let response = self
            .get_json_with_retry(
                "/api/v1/exchange-rate",
                None,
                &[("baseCurrency", "USD"), ("quoteCurrency", "KRW")],
            )
            .await;
        Ok(fx_rate_from_response(
            response,
            self.config.default_usd_krw_rate,
        ))
    }

    async fn get_candles(&self, symbol: &str, count: usize) -> Result<Vec<CandleDto>, TossError> {
        let count_str = count.clamp(1, 200).to_string();
        let val = self
            .get_json_with_retry(
                "/api/v1/candles",
                None,
                &[
                    ("symbol", symbol),
                    ("interval", "1d"),
                    ("count", &count_str),
                ],
            )
            .await?;

        let env: ApiEnvelope<CandlePageDto> = serde_json::from_value(val)
            .map_err(|e| TossError::Parse(format!("candles: {e}")))?;
        Ok(env.result.candles)
    }
}

fn map_holding_dto(
    item: HoldingItemDto,
    overrides: &[AssetClassificationOverride],
) -> Holding {
    let currency = item.resolved_currency();
    let (track, asset_class, fx_exposure) =
        classify_holding(&item.symbol, &item.name, currency, overrides);
    let purchase_amount = item
        .market_value
        .purchase_amount
        .unwrap_or_else(|| item.quantity * item.average_purchase_price);

    Holding {
        symbol: item.symbol,
        name: item.name,
        currency,
        track,
        asset_class,
        fx_exposure,
        quantity: item.quantity,
        avg_purchase_price: item.average_purchase_price,
        last_price: item.last_price,
        evaluation_amount: item.market_value.amount,
        purchase_amount,
        profit_loss: item.profit_loss.amount,
        // Toss Open API returns `rate` as a decimal fraction (e.g. 0.1077 -> 10.77%).
        profit_loss_rate: item.profit_loss.rate * dec!(100),
    }
}

fn mask_account_no(raw: &str) -> String {
    let chars: Vec<char> = raw.chars().collect();
    if chars.len() <= 6 {
        "***".to_string()
    } else {
        let head: String = chars.iter().take(4).collect();
        let tail: String = chars.iter().skip(chars.len() - 4).collect();
        format!("{head}***{tail}")
    }
}

/// Deterministic offline mock provider simulating a realistic 2-Track portfolio.
///
/// Cash goes through the same response handling as the live client, so the failure options
/// below exercise the real missing-value path without any network call.
pub struct MockTossClient {
    fx_usd_krw: Decimal,
    fx_lookup_fails: bool,
    krw_cash: MockCash,
    usd_cash: MockCash,
}

/// Simulated `/api/v1/buying-power` outcome for one currency.
#[derive(Debug, Clone, Copy)]
enum MockCash {
    Amount(Decimal),
    LookupFails,
}

impl MockTossClient {
    pub fn new(fx_usd_krw: Decimal) -> Self {
        Self {
            fx_usd_krw,
            fx_lookup_fails: false,
            krw_cash: MockCash::Amount(dec!(3500000)),
            usd_cash: MockCash::Amount(dec!(2200.00)),
        }
    }

    /// Simulates a failed exchange-rate lookup: the mock's rate is then used as the fallback.
    pub fn with_fx_lookup_failure(mut self) -> Self {
        self.fx_lookup_fails = true;
        self
    }

    fn mock_fx_rate(&self) -> FxRate {
        let response = if self.fx_lookup_fails {
            Err(TossError::Api {
                status: 500,
                body: "mock exchange-rate failure".to_string(),
            })
        } else {
            Ok(serde_json::json!({
                "result": {
                    "baseCurrency": "USD",
                    "quoteCurrency": "KRW",
                    "rate": self.fx_usd_krw.to_string()
                }
            }))
        };
        fx_rate_from_response(response, self.fx_usd_krw)
    }

    /// Simulates a failed buying-power lookup for `currency`.
    pub fn with_cash_lookup_failure(mut self, currency: Currency) -> Self {
        *self.cash_slot(currency) = MockCash::LookupFails;
        self
    }

    /// Simulates a successful buying-power lookup returning `amount` (use 0 for a real zero).
    pub fn with_cash(mut self, currency: Currency, amount: Decimal) -> Self {
        *self.cash_slot(currency) = MockCash::Amount(amount);
        self
    }

    fn cash_slot(&mut self, currency: Currency) -> &mut MockCash {
        match currency {
            Currency::Krw => &mut self.krw_cash,
            Currency::Usd => &mut self.usd_cash,
        }
    }

    fn mock_buying_power(&self, currency: Currency) -> Option<Decimal> {
        let slot = match currency {
            Currency::Krw => self.krw_cash,
            Currency::Usd => self.usd_cash,
        };
        let response = match slot {
            MockCash::Amount(amount) => Ok(serde_json::json!({
                "result": { "currency": currency.to_string(), "cashBuyingPower": amount.to_string() }
            })),
            MockCash::LookupFails => Err(TossError::Api {
                status: 500,
                body: "mock buying-power failure".to_string(),
            }),
        };
        buying_power_from_response(response, currency)
    }
}

impl Default for MockTossClient {
    fn default() -> Self {
        Self::new(dec!(1415.50))
    }
}

#[async_trait]
impl TossDataProvider for MockTossClient {
    async fn list_accounts(&self) -> Result<Vec<AccountInfo>, TossError> {
        Ok(vec![AccountInfo {
            account_no: "12345678901".to_string(),
            account_seq: 1,
            account_type: "BROKERAGE".to_string(),
        }])
    }

    async fn fetch_portfolio_snapshot(
        &self,
        overrides: &[AssetClassificationOverride],
    ) -> Result<PortfolioSnapshot, TossError> {
        let mk = |symbol: &str,
                  name: &str,
                  country: &str,
                  currency: &str,
                  qty: Decimal,
                  avg: Decimal,
                  last: Decimal,
                  eval: Decimal,
                  pl: Decimal,
                  rate_pct: Decimal| HoldingItemDto {
            symbol: symbol.to_string(),
            name: name.to_string(),
            market_country: Some(country.to_string()),
            currency: Some(currency.to_string()),
            quantity: qty,
            average_purchase_price: avg,
            last_price: last,
            market_value: ItemMarketValue {
                purchase_amount: Some(qty * avg),
                amount: eval,
                amount_after_cost: None,
            },
            profit_loss: ItemProfitLoss {
                amount: pl,
                amount_after_cost: None,
                rate: rate_pct / dec!(100),
                rate_after_cost: None,
            },
        };

        let raw_items = vec![
            mk("005930", "삼성전자", "KR", "KRW", dec!(45), dec!(68000), dec!(73500), dec!(3307500), dec!(247500), dec!(8.09)),
            mk("000660", "SK하이닉스", "KR", "KRW", dec!(12), dec!(175000), dec!(198000), dec!(2376000), dec!(276000), dec!(13.14)),
            mk("360750", "TIGER 미국S&P500", "KR", "KRW", dec!(320), dec!(18200), dec!(20650), dec!(6608000), dec!(784000), dec!(13.46)),
            mk("379810", "KODEX 미국나스닥100(H)", "KR", "KRW", dec!(140), dec!(14900), dec!(16100), dec!(2254000), dec!(168000), dec!(8.05)),
            mk("VOO", "Vanguard S&P 500 ETF", "US", "USD", dec!(10), dec!(480.00), dec!(542.50), dec!(5425.00), dec!(625.00), dec!(13.02)),
            mk("QQQM", "Invesco NASDAQ 100 ETF", "US", "USD", dec!(14), dec!(192.00), dec!(214.00), dec!(2996.00), dec!(308.00), dec!(11.46)),
            mk("NVDA", "NVIDIA Corporation", "US", "USD", dec!(18), dec!(118.00), dec!(139.50), dec!(2511.00), dec!(387.00), dec!(18.22)),
            mk("MSFT", "Microsoft Corporation", "US", "USD", dec!(4), dec!(410.00), dec!(438.00), dec!(1752.00), dec!(112.00), dec!(6.83)),
        ];

        let holdings = raw_items
            .into_iter()
            .map(|item| map_holding_dto(item, overrides))
            .collect();

        Ok(PortfolioSnapshot::new(
            Uuid::new_v4(),
            Utc::now(),
            1,
            "1234***8901".to_string(),
            self.mock_fx_rate(),
            holdings,
            fetched_cash([
                (Currency::Krw, self.mock_buying_power(Currency::Krw)),
                (Currency::Usd, self.mock_buying_power(Currency::Usd)),
            ]),
        )
        .with_source(DataSource::Mock))
    }

    async fn get_exchange_rate_usd_krw(&self) -> Result<FxRate, TossError> {
        Ok(self.mock_fx_rate())
    }

    async fn get_candles(&self, symbol: &str, count: usize) -> Result<Vec<CandleDto>, TossError> {
        let total = count.clamp(1, 180);
        let seed: u64 = symbol
            .bytes()
            .fold(17_u64, |acc, b| acc.wrapping_mul(31).wrapping_add(b as u64));
        let is_kr = symbol.len() == 6 && symbol.chars().all(|c| c.is_ascii_digit());
        let base_price = if is_kr { 70_000.0 } else { 220.0 };
        let currency = if is_kr { "KRW" } else { "USD" };

        let mut price = base_price * (0.85 + ((seed % 30) as f64) / 100.0);
        let mut oldest_first = Vec::with_capacity(total);
        let start_day = Utc::now() - ChronoDuration::days(total as i64 + 5);

        for i in 0..total {
            let phase = ((i as f64) * 0.25 + (seed % 19) as f64).sin();
            let drift = 0.0012 + phase * 0.018;
            let open = price;
            let close = (open * (1.0 + drift)).max(1.0);
            let wick = open * (0.006 + (((i as u64 + seed) % 7) as f64) * 0.002);
            let high = open.max(close) + wick;
            let low = (open.min(close) - wick).max(0.5);
            let vol = (120_000 + ((seed + i as u64 * 173) % 450_000)) as i64;

            let dt = start_day + ChronoDuration::days(i as i64);
            let round = |v: f64| -> Decimal {
                let d = Decimal::from_f64_retain(v).unwrap_or(dec!(100));
                if is_kr {
                    d.round_dp(0)
                } else {
                    d.round_dp(2)
                }
            };

            let o = round(open);
            let c = round(close);
            let h = round(high).max(o.max(c));
            let l = round(low).min(o.min(c));

            oldest_first.push(CandleDto {
                timestamp: dt.format("%Y-%m-%dT00:00:00+09:00").to_string(),
                open_price: o,
                high_price: h,
                low_price: l,
                close_price: c,
                volume: Some(Decimal::from(vol)),
                currency: Some(currency.to_string()),
            });
            price = close;
        }

        // Toss Open API returns newest-first descending candles.
        oldest_first.reverse();
        Ok(oldest_first)
    }
}

#[cfg(test)]
mod tests {
    use pbai_core::{AssetClass, FxExposure, Track};

    use super::*;

    #[tokio::test]
    async fn mock_provider_returns_classified_two_track_snapshot() {
        let client = MockTossClient::default();
        let snap = client
            .fetch_portfolio_snapshot(&[])
            .await
            .expect("mock snapshot");

        assert_eq!(snap.holdings.len(), 8);
        assert!(snap
            .holdings
            .iter()
            .any(|h| h.track == Track::KrwTrack && h.asset_class == AssetClass::KrListedGlobalEtf));
        assert!(snap.holdings.iter().any(|h| {
            h.symbol == "379810" && h.fx_exposure == FxExposure::KrwHedgedGlobal
        }));
        assert!(snap
            .holdings
            .iter()
            .any(|h| h.track == Track::UsdDirectTrack && h.asset_class == AssetClass::UsEtf));

        assert_eq!(snap.source, Some(DataSource::Mock));
        assert_eq!(snap.cash_for(Currency::Krw), Some(dec!(3500000)));
        assert_eq!(snap.cash_for(Currency::Usd), Some(dec!(2200.00)));

        let candles = client.get_candles("005930", 60).await.expect("mock candles");
        assert_eq!(candles.len(), 60);
        for c in &candles {
            assert!(c.high_price >= c.open_price.max(c.close_price));
            assert!(c.low_price <= c.open_price.min(c.close_price));
        }
    }

    fn buying_power_json(body: &str) -> Result<serde_json::Value, TossError> {
        Ok(serde_json::from_str(body).unwrap())
    }

    #[test]
    fn buying_power_response_keeps_real_zero_and_marks_failures_missing() {
        assert_eq!(
            buying_power_from_response(
                buying_power_json(r#"{"result":{"currency":"USD","cashBuyingPower":"0"}}"#),
                Currency::Usd
            ),
            Some(Decimal::ZERO)
        );
        assert_eq!(
            buying_power_from_response(
                buying_power_json(r#"{"result":{"cashBuyingPower":"1250.5"}}"#),
                Currency::Usd
            ),
            Some(dec!(1250.5))
        );
        // Network/API failure.
        assert_eq!(
            buying_power_from_response(
                Err(TossError::Api {
                    status: 500,
                    body: "boom".to_string()
                }),
                Currency::Krw
            ),
            None
        );
        // Field absent: used to become 0 through `serde(default)`.
        assert_eq!(
            buying_power_from_response(buying_power_json(r#"{"result":{}}"#), Currency::Krw),
            None
        );
        // Unparseable amount.
        assert_eq!(
            buying_power_from_response(
                buying_power_json(r#"{"result":{"cashBuyingPower":"n/a"}}"#),
                Currency::Krw
            ),
            None
        );
        // Response for another currency (rejection adapted from flow.patch).
        assert_eq!(
            buying_power_from_response(
                buying_power_json(r#"{"result":{"currency":"KRW","cashBuyingPower":"5000"}}"#),
                Currency::Usd
            ),
            None
        );
    }

    #[test]
    fn failed_lookups_are_left_out_of_the_snapshot_cash() {
        let cash = fetched_cash([(Currency::Krw, Some(Decimal::ZERO)), (Currency::Usd, None)]);
        assert_eq!(cash.len(), 1);
        assert_eq!(cash[0].currency, Currency::Krw);
        assert_eq!(cash[0].buying_power, Decimal::ZERO);
    }

    #[tokio::test]
    async fn mock_cash_failure_and_real_zero_follow_the_live_path() {
        let snap = MockTossClient::default()
            .with_cash_lookup_failure(Currency::Usd)
            .with_cash(Currency::Krw, Decimal::ZERO)
            .fetch_portfolio_snapshot(&[])
            .await
            .unwrap();
        assert_eq!(snap.cash_status(Currency::Usd), pbai_core::CashStatus::Missing);
        assert_eq!(snap.cash_for(Currency::Krw), Some(Decimal::ZERO));
        assert!(!snap.cash_complete());
    }

    #[test]
    fn fx_response_marks_fallback_only_when_the_rate_is_not_read() {
        let ok = fx_rate_from_response(
            Ok(serde_json::json!({
                "result": { "baseCurrency": "USD", "quoteCurrency": "KRW", "rate": "1380.5" }
            })),
            dec!(1400),
        );
        assert_eq!(ok, FxRate::fetched(dec!(1380.5)));

        let failed = fx_rate_from_response(
            Err(TossError::Api {
                status: 503,
                body: String::new(),
            }),
            dec!(1400),
        );
        assert_eq!(failed, FxRate::fallback(dec!(1400)));

        let unreadable = fx_rate_from_response(Ok(serde_json::json!({ "result": {} })), dec!(1400));
        assert_eq!(unreadable.source, pbai_core::FxSource::ConfigFallback);

        let reversed = fx_rate_from_response(
            Ok(serde_json::json!({
                "result": { "baseCurrency": "KRW", "quoteCurrency": "USD", "rate": "0.0007" }
            })),
            dec!(1400),
        );
        assert_eq!(reversed, FxRate::fallback(dec!(1400)));
    }

    #[test]
    fn implausible_or_wrong_pair_fx_responses_become_fallback() {
        for bad in [
            serde_json::json!({"result":{"items":[{"baseCurrency":"KRW","quoteCurrency":"USD","rate":0.00072}]}}),
            serde_json::json!({"items":[{"base":"USD","quote":"JPY","rate":150}]}),
            serde_json::json!({"rate":0.00072}),
        ] {
            assert_eq!(
                fx_rate_from_response(Ok(bad), dec!(1400)),
                FxRate::fallback(dec!(1400))
            );
        }
        assert_eq!(
            fx_rate_from_response(Ok(serde_json::json!({"rate":1450})), dec!(1400)),
            FxRate::fetched(dec!(1450))
        );
    }

    #[tokio::test]
    async fn mock_fx_failure_marks_the_snapshot_rate_as_fallback() {
        let normal = MockTossClient::default().fetch_portfolio_snapshot(&[]).await.unwrap();
        assert_eq!(normal.fx_source, pbai_core::FxSource::Fetched);

        let snap = MockTossClient::default()
            .with_fx_lookup_failure()
            .fetch_portfolio_snapshot(&[])
            .await
            .unwrap();
        assert_eq!(snap.fx_source, pbai_core::FxSource::ConfigFallback);
        assert_eq!(snap.fx_usd_krw, dec!(1415.50));
    }
}
