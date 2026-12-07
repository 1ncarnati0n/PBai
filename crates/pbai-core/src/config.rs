use std::fmt;
use std::path::PathBuf;
use std::str::FromStr;

use rust_decimal::{dec, Decimal};
use secrecy::{ExposeSecret, SecretString};
use thiserror::Error;

/// Configuration errors produced while loading or validating `.env` settings.
#[derive(Debug, Error)]
pub enum ConfigError {
    #[error("필수 환경변수 {0} 가 설정되지 않았습니다 (.env 파일을 확인하세요)")]
    MissingEnv(&'static str),
    #[error("환경변수 {key} 값이 올바르지 않습니다: {reason}")]
    InvalidEnv { key: &'static str, reason: String },
}

/// Toss Securities Open API configuration (Read-Only client).
#[derive(Clone)]
pub struct TossConfig {
    pub client_id: Option<String>,
    pub client_secret: Option<SecretString>,
    pub account_seq: Option<i64>,
    pub base_url: String,
    pub default_usd_krw_rate: Decimal,
}

impl fmt::Debug for TossConfig {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("TossConfig")
            .field("client_id", &self.client_id.as_deref().map(redact_preview))
            .field(
                "client_secret",
                &self.client_secret.as_ref().map(|_| "[REDACTED]"),
            )
            .field("account_seq", &self.account_seq)
            .field("base_url", &self.base_url)
            .field("default_usd_krw_rate", &self.default_usd_krw_rate)
            .finish()
    }
}

impl TossConfig {
    /// Returns validated `(client_id, client_secret)` required for live API calls.
    pub fn require_credentials(&self) -> Result<(&str, &SecretString), ConfigError> {
        let client_id = self
            .client_id
            .as_deref()
            .filter(|v| !v.trim().is_empty())
            .ok_or(ConfigError::MissingEnv("TOSS_CLIENT_ID"))?;
        let client_secret = self
            .client_secret
            .as_ref()
            .filter(|v| !v.expose_secret().trim().is_empty())
            .ok_or(ConfigError::MissingEnv("TOSS_CLIENT_SECRET"))?;
        Ok((client_id, client_secret))
    }

    pub fn is_configured(&self) -> bool {
        self.require_credentials().is_ok()
    }
}

/// Anthropic Claude API configuration.
#[derive(Clone)]
pub struct ClaudeConfig {
    pub api_key: Option<SecretString>,
    pub model_daily: String,
    pub model_strategic: String,
    pub base_url: String,
}

impl fmt::Debug for ClaudeConfig {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("ClaudeConfig")
            .field("api_key", &self.api_key.as_ref().map(|_| "[REDACTED]"))
            .field("model_daily", &self.model_daily)
            .field("model_strategic", &self.model_strategic)
            .field("base_url", &self.base_url)
            .finish()
    }
}

impl ClaudeConfig {
    /// Returns validated API key required for calling Claude.
    pub fn require_api_key(&self) -> Result<&SecretString, ConfigError> {
        self.api_key
            .as_ref()
            .filter(|v| !v.expose_secret().trim().is_empty())
            .ok_or(ConfigError::MissingEnv("ANTHROPIC_API_KEY"))
    }

    pub fn is_configured(&self) -> bool {
        self.require_api_key().is_ok()
    }
}

/// Local persistence configuration.
#[derive(Clone, Debug)]
pub struct StorageConfig {
    pub db_path: PathBuf,
}

/// Top-level application configuration loaded from `.env` and process environment.
#[derive(Clone, Debug)]
pub struct AppConfig {
    pub env_file_loaded: bool,
    pub toss: TossConfig,
    pub claude: ClaudeConfig,
    pub storage: StorageConfig,
}

impl AppConfig {
    /// Loads configuration from `.env` (if present) and environment variables.
    pub fn from_env() -> Result<Self, ConfigError> {
        let env_file_loaded = dotenvy::dotenv().is_ok();

        let toss_client_id = non_empty_env("TOSS_CLIENT_ID");
        let toss_client_secret = non_empty_env("TOSS_CLIENT_SECRET").map(SecretString::from);

        let account_seq = match non_empty_env("TOSS_ACCOUNT_SEQ") {
            Some(raw) => Some(raw.parse::<i64>().map_err(|e| ConfigError::InvalidEnv {
                key: "TOSS_ACCOUNT_SEQ",
                reason: e.to_string(),
            })?),
            None => None,
        };

        let toss_base_url = non_empty_env("TOSS_BASE_URL")
            .unwrap_or_else(|| "https://openapi.tossinvest.com".to_string());

        let default_usd_krw_rate = match non_empty_env("DEFAULT_USD_KRW_RATE") {
            Some(raw) => Decimal::from_str(&raw).map_err(|e| ConfigError::InvalidEnv {
                key: "DEFAULT_USD_KRW_RATE",
                reason: e.to_string(),
            })?,
            None => dec!(1400.0),
        };

        let anthropic_api_key = non_empty_env("ANTHROPIC_API_KEY").map(SecretString::from);
        let model_daily = non_empty_env("CLAUDE_MODEL_DAILY")
            .unwrap_or_else(|| "claude-sonnet-4-6".to_string());
        let model_strategic = non_empty_env("CLAUDE_MODEL_STRATEGIC")
            .unwrap_or_else(|| "claude-opus-4-6".to_string());
        let claude_base_url = non_empty_env("ANTHROPIC_BASE_URL")
            .unwrap_or_else(|| "https://api.anthropic.com".to_string());

        let db_path = PathBuf::from(
            non_empty_env("PBAI_DB_PATH").unwrap_or_else(|| "data/pbai.db".to_string()),
        );

        Ok(Self {
            env_file_loaded,
            toss: TossConfig {
                client_id: toss_client_id,
                client_secret: toss_client_secret,
                account_seq,
                base_url: toss_base_url,
                default_usd_krw_rate,
            },
            claude: ClaudeConfig {
                api_key: anthropic_api_key,
                model_daily,
                model_strategic,
                base_url: claude_base_url,
            },
            storage: StorageConfig { db_path },
        })
    }
}

fn non_empty_env(key: &str) -> Option<String> {
    std::env::var(key)
        .ok()
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty())
}

fn redact_preview(value: &str) -> String {
    let chars: Vec<char> = value.chars().collect();
    if chars.len() <= 8 {
        "***".to_string()
    } else {
        let head: String = chars.iter().take(4).collect();
        let tail: String = chars.iter().skip(chars.len() - 4).collect();
        format!("{head}***{tail}")
    }
}
