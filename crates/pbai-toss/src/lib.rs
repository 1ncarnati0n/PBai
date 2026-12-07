//! Strictly Read-Only Toss Securities Open API client + Mock provider.
//!
//! No order-placement, modification, or cancellation endpoints are implemented here.

pub mod dto;

use std::sync::Arc;
use std::time::Duration;

use async_trait::async_trait;
use chrono::{DateTime, Duration as ChronoDuration, Utc};
use pbai_core::{
    classify_holding, AssetClassificationOverride, CashBalance, ConfigError, Currency, Holding,
    PortfolioSnapshot, TossConfig,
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
    AccountInfo, ApiEnvelope, BuyingPowerDto, CandleDto, HoldingItemDto, HoldingsResponse,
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
    async fn get_exchange_rate_usd_krw(&self) -> Result<Decimal, TossError>;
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

    async fn fetch_buying_power(&self, account_seq: i64, currency: &str) -> Decimal {
        match self
            .get_json_with_retry(
                "/api/v1/buying-power",
                Some(account_seq),
                &[("currency", currency)],
            )
            .await
        {
            Ok(val) => match serde_json::from_value::<ApiEnvelope<BuyingPowerDto>>(val) {
                Ok(env) => env.result.cash_buying_power,
                Err(e) => {
                    warn!("buying-power({currency}) 파싱 실패, 0으로 대체: {e}");
                    Decimal::ZERO
                }
            },
            Err(e) => {
                warn!("buying-power({currency}) 조회 실패, 0으로 대체: {e}");
                Decimal::ZERO
            }
        }
    }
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

        let krw_cash = self.fetch_buying_power(account.account_seq, "KRW").await;
        let usd_cash = self.fetch_buying_power(account.account_seq, "USD").await;
        let fx_usd_krw = self.get_exchange_rate_usd_krw().await?;

        let holdings = holdings_env
            .result
            .items
            .into_iter()
            .map(|item| map_holding_dto(item, overrides))
            .collect();

        Ok(PortfolioSnapshot {
            id: Uuid::new_v4(),
            captured_at: Utc::now(),
            account_seq: account.account_seq,
            account_no_masked: mask_account_no(&account.account_no),
            fx_usd_krw,
            holdings,
            cash: vec![
                CashBalance {
                    currency: Currency::Krw,
                    buying_power: krw_cash,
                },
                CashBalance {
                    currency: Currency::Usd,
                    buying_power: usd_cash,
                },
            ],
        })
    }

    async fn get_exchange_rate_usd_krw(&self) -> Result<Decimal, TossError> {
        match self
            .get_json_with_retry("/api/v1/exchange-rate", None, &[])
            .await
        {
            Ok(val) => {
                if let Some(rate) = dto::extract_usd_krw_rate(&val) {
                    Ok(rate)
                } else {
                    warn!(
                        "환율 응답에서 USD/KRW 값을 추출하지 못해 기본값({})을 사용합니다: {}",
                        self.config.default_usd_krw_rate, val
                    );
                    Ok(self.config.default_usd_krw_rate)
                }
            }
            Err(e) => {
                warn!(
                    "환율 API 조회 실패({e}), 기본값({}) 사용",
                    self.config.default_usd_krw_rate
                );
                Ok(self.config.default_usd_krw_rate)
            }
        }
    }

    async fn get_candles(&self, symbol: &str, count: usize) -> Result<Vec<CandleDto>, TossError> {
        let count_str = count.to_string();
        let val = self
            .get_json_with_retry(
                "/api/v1/candles",
                None,
                &[("symbol", symbol), ("count", &count_str)],
            )
            .await?;

        if let Ok(env) = serde_json::from_value::<ApiEnvelope<Vec<CandleDto>>>(val.clone()) {
            return Ok(env.result);
        }
        #[derive(serde::Deserialize)]
        struct ItemsWrap {
            items: Vec<CandleDto>,
        }
        let env: ApiEnvelope<ItemsWrap> = serde_json::from_value(val)
            .map_err(|e| TossError::Parse(format!("candles: {e}")))?;
        Ok(env.result.items)
    }
}

fn map_holding_dto(
    item: HoldingItemDto,
    overrides: &[AssetClassificationOverride],
) -> Holding {
    let currency = item.resolved_currency();
    let (track, asset_class, fx_exposure) =
        classify_holding(&item.symbol, &item.name, currency, overrides);
    let purchase_amount = item.quantity * item.average_purchase_price;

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
        evaluation_amount: item.evaluation_amount,
        purchase_amount,
        profit_loss: item.profit_loss,
        profit_loss_rate: item.profit_loss_rate,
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
pub struct MockTossClient {
    fx_usd_krw: Decimal,
}

impl MockTossClient {
    pub fn new(fx_usd_krw: Decimal) -> Self {
        Self { fx_usd_krw }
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
        let raw_items = vec![
            HoldingItemDto {
                symbol: "005930".to_string(),
                name: "삼성전자".to_string(),
                quantity: dec!(45),
                average_purchase_price: dec!(68000),
                last_price: dec!(73500),
                evaluation_amount: dec!(3307500),
                profit_loss: dec!(247500),
                profit_loss_rate: dec!(8.09),
                currency: Some("KRW".to_string()),
                market: Some("KRX".to_string()),
            },
            HoldingItemDto {
                symbol: "000660".to_string(),
                name: "SK하이닉스".to_string(),
                quantity: dec!(12),
                average_purchase_price: dec!(175000),
                last_price: dec!(198000),
                evaluation_amount: dec!(2376000),
                profit_loss: dec!(276000),
                profit_loss_rate: dec!(13.14),
                currency: Some("KRW".to_string()),
                market: Some("KRX".to_string()),
            },
            HoldingItemDto {
                symbol: "360750".to_string(),
                name: "TIGER 미국S&P500".to_string(),
                quantity: dec!(320),
                average_purchase_price: dec!(18200),
                last_price: dec!(20650),
                evaluation_amount: dec!(6608000),
                profit_loss: dec!(784000),
                profit_loss_rate: dec!(13.46),
                currency: Some("KRW".to_string()),
                market: Some("KRX".to_string()),
            },
            HoldingItemDto {
                symbol: "379810".to_string(),
                name: "KODEX 미국나스닥100(H)".to_string(),
                quantity: dec!(140),
                average_purchase_price: dec!(14900),
                last_price: dec!(16100),
                evaluation_amount: dec!(2254000),
                profit_loss: dec!(168000),
                profit_loss_rate: dec!(8.05),
                currency: Some("KRW".to_string()),
                market: Some("KRX".to_string()),
            },
            HoldingItemDto {
                symbol: "VOO".to_string(),
                name: "Vanguard S&P 500 ETF".to_string(),
                quantity: dec!(10),
                average_purchase_price: dec!(480.00),
                last_price: dec!(542.50),
                evaluation_amount: dec!(5425.00),
                profit_loss: dec!(625.00),
                profit_loss_rate: dec!(13.02),
                currency: Some("USD".to_string()),
                market: Some("NYSE".to_string()),
            },
            HoldingItemDto {
                symbol: "QQQM".to_string(),
                name: "Invesco NASDAQ 100 ETF".to_string(),
                quantity: dec!(14),
                average_purchase_price: dec!(192.00),
                last_price: dec!(214.00),
                evaluation_amount: dec!(2996.00),
                profit_loss: dec!(308.00),
                profit_loss_rate: dec!(11.46),
                currency: Some("USD".to_string()),
                market: Some("NASDAQ".to_string()),
            },
            HoldingItemDto {
                symbol: "NVDA".to_string(),
                name: "NVIDIA Corporation".to_string(),
                quantity: dec!(18),
                average_purchase_price: dec!(118.00),
                last_price: dec!(139.50),
                evaluation_amount: dec!(2511.00),
                profit_loss: dec!(387.00),
                profit_loss_rate: dec!(18.22),
                currency: Some("USD".to_string()),
                market: Some("NASDAQ".to_string()),
            },
            HoldingItemDto {
                symbol: "MSFT".to_string(),
                name: "Microsoft Corporation".to_string(),
                quantity: dec!(4),
                average_purchase_price: dec!(410.00),
                last_price: dec!(438.00),
                evaluation_amount: dec!(1752.00),
                profit_loss: dec!(112.00),
                profit_loss_rate: dec!(6.83),
                currency: Some("USD".to_string()),
                market: Some("NASDAQ".to_string()),
            },
        ];

        let holdings = raw_items
            .into_iter()
            .map(|item| map_holding_dto(item, overrides))
            .collect();

        Ok(PortfolioSnapshot {
            id: Uuid::new_v4(),
            captured_at: Utc::now(),
            account_seq: 1,
            account_no_masked: "1234***8901".to_string(),
            fx_usd_krw: self.fx_usd_krw,
            holdings,
            cash: vec![
                CashBalance {
                    currency: Currency::Krw,
                    buying_power: dec!(3500000),
                },
                CashBalance {
                    currency: Currency::Usd,
                    buying_power: dec!(2200.00),
                },
            ],
        })
    }

    async fn get_exchange_rate_usd_krw(&self) -> Result<Decimal, TossError> {
        Ok(self.fx_usd_krw)
    }

    async fn get_candles(&self, _symbol: &str, _count: usize) -> Result<Vec<CandleDto>, TossError> {
        Ok(vec![])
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
    }
}
