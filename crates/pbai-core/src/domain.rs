use std::fmt;

use chrono::{DateTime, Datelike, Utc};
use rust_decimal::{dec, Decimal};
use serde::{Deserialize, Serialize};
use uuid::Uuid;

/// Settlement/trading currency of a holding or cash balance.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum Currency {
    Krw,
    Usd,
}

impl fmt::Display for Currency {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Currency::Krw => write!(f, "KRW"),
            Currency::Usd => write!(f, "USD"),
        }
    }
}

/// Two-track investment structure separating KRW domestic/listed-global ETFs from direct USD investing.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Track {
    KrwTrack,
    UsdDirectTrack,
}

impl Track {
    pub fn label(&self) -> &'static str {
        match self {
            Track::KrwTrack => "Track A (원화/국내상장해외ETF)",
            Track::UsdDirectTrack => "Track B (미국달러직접)",
        }
    }
}

impl fmt::Display for Track {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}", self.label())
    }
}

/// Granular asset classification within the 2-Track framework.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum AssetClass {
    KrEquity,
    KrListedGlobalEtf,
    KrwCash,
    UsEquity,
    UsEtf,
    UsdCash,
}

impl AssetClass {
    pub fn label(&self) -> &'static str {
        match self {
            AssetClass::KrEquity => "국내주식",
            AssetClass::KrListedGlobalEtf => "국내상장 해외ETF",
            AssetClass::KrwCash => "원화현금",
            AssetClass::UsEquity => "미국주식",
            AssetClass::UsEtf => "미국ETF",
            AssetClass::UsdCash => "달러현금",
        }
    }

    pub fn track(&self) -> Track {
        match self {
            AssetClass::KrEquity | AssetClass::KrListedGlobalEtf | AssetClass::KrwCash => {
                Track::KrwTrack
            }
            AssetClass::UsEquity | AssetClass::UsEtf | AssetClass::UsdCash => {
                Track::UsdDirectTrack
            }
        }
    }

    pub fn is_cash(&self) -> bool {
        matches!(self, AssetClass::KrwCash | AssetClass::UsdCash)
    }
}

impl fmt::Display for AssetClass {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}", self.label())
    }
}

/// True underlying FX exposure (distinguishing unhedged KR-listed global ETFs from hedged ones).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum FxExposure {
    KrwPure,
    KrwHedgedGlobal,
    KrwUnhedgedGlobal,
    UsdDirect,
}

impl FxExposure {
    pub fn label(&self) -> &'static str {
        match self {
            FxExposure::KrwPure => "원화 순수",
            FxExposure::KrwHedgedGlobal => "원화 환헤지(H)",
            FxExposure::KrwUnhedgedGlobal => "원화거래·달러환노출(UH)",
            FxExposure::UsdDirect => "미국 달러 직접노출",
        }
    }

    pub fn is_usd_exposed(&self) -> bool {
        matches!(
            self,
            FxExposure::KrwUnhedgedGlobal | FxExposure::UsdDirect
        )
    }
}

impl fmt::Display for FxExposure {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}", self.label())
    }
}

/// User override for classifying an individual ticker/symbol.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AssetClassificationOverride {
    pub symbol: String,
    pub track: Track,
    pub asset_class: AssetClass,
    pub fx_exposure: FxExposure,
    pub note: Option<String>,
}

/// Normalized position held in a brokerage account.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Holding {
    pub symbol: String,
    pub name: String,
    pub currency: Currency,
    pub track: Track,
    pub asset_class: AssetClass,
    pub fx_exposure: FxExposure,
    pub quantity: Decimal,
    pub avg_purchase_price: Decimal,
    pub last_price: Decimal,
    pub evaluation_amount: Decimal,
    pub purchase_amount: Decimal,
    pub profit_loss: Decimal,
    pub profit_loss_rate: Decimal,
}

/// Cash buying power in a specific settlement currency.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CashBalance {
    pub currency: Currency,
    pub buying_power: Decimal,
}

/// Point-in-time snapshot of the user's Toss Securities account.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PortfolioSnapshot {
    pub id: Uuid,
    pub captured_at: DateTime<Utc>,
    pub account_seq: i64,
    pub account_no_masked: String,
    pub fx_usd_krw: Decimal,
    pub holdings: Vec<Holding>,
    pub cash: Vec<CashBalance>,
}

impl PortfolioSnapshot {
    pub fn cash_for(&self, currency: Currency) -> Decimal {
        self.cash
            .iter()
            .filter(|c| c.currency == currency)
            .map(|c| c.buying_power)
            .sum()
    }
}

/// Investment Policy Statement (IPS) governing target weights and risk limits across both tracks.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct IpsPolicy {
    pub target_track_a_pct: Decimal,
    pub target_track_b_pct: Decimal,
    pub kr_equity_pct: Decimal,
    pub kr_listed_global_etf_pct: Decimal,
    pub krw_cash_pct: Decimal,
    pub us_equity_pct: Decimal,
    pub us_etf_pct: Decimal,
    pub usd_cash_pct: Decimal,
    pub max_single_holding_pct: Decimal,
    pub min_total_cash_pct: Decimal,
    pub monthly_contribution_krw: Decimal,
    pub fx_high_threshold_krw: Decimal,
    pub fx_low_threshold_krw: Decimal,
    pub investment_thesis: String,
}

impl Default for IpsPolicy {
    fn default() -> Self {
        Self {
            target_track_a_pct: dec!(50),
            target_track_b_pct: dec!(50),
            kr_equity_pct: dec!(30),
            kr_listed_global_etf_pct: dec!(60),
            krw_cash_pct: dec!(10),
            us_equity_pct: dec!(40),
            us_etf_pct: dec!(50),
            usd_cash_pct: dec!(10),
            max_single_holding_pct: dec!(20),
            min_total_cash_pct: dec!(5),
            monthly_contribution_krw: dec!(1_000_000),
            fx_high_threshold_krw: dec!(1450),
            fx_low_threshold_krw: dec!(1300),
            investment_thesis: "Track A(원화/국내상장 해외ETF)와 Track B(미국달러 직접투자)를 50:50 균형으로 운용하며, 환율 수준과 목표 비중 괴리에 따라 신규 적립금을 탄력 배분한다.".to_string(),
        }
    }
}

/// Strategy review & planning horizon.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum StrategyHorizon {
    Daily,
    Weekly,
    Monthly,
    Quarterly,
}

impl StrategyHorizon {
    pub fn as_str(&self) -> &'static str {
        match self {
            StrategyHorizon::Daily => "daily",
            StrategyHorizon::Weekly => "weekly",
            StrategyHorizon::Monthly => "monthly",
            StrategyHorizon::Quarterly => "quarterly",
        }
    }

    pub fn label_ko(&self) -> &'static str {
        match self {
            StrategyHorizon::Daily => "일간 전략",
            StrategyHorizon::Weekly => "주간 전략",
            StrategyHorizon::Monthly => "월간 전략",
            StrategyHorizon::Quarterly => "분기 전략",
        }
    }

    /// Returns upper horizons in top-down order whose active strategy guides this horizon.
    pub fn upper_horizons(&self) -> Vec<StrategyHorizon> {
        match self {
            StrategyHorizon::Daily => vec![
                StrategyHorizon::Quarterly,
                StrategyHorizon::Monthly,
                StrategyHorizon::Weekly,
            ],
            StrategyHorizon::Weekly => vec![StrategyHorizon::Quarterly, StrategyHorizon::Monthly],
            StrategyHorizon::Monthly => vec![StrategyHorizon::Quarterly],
            StrategyHorizon::Quarterly => vec![],
        }
    }

    /// Canonical period identifier for deduplication and timeline display.
    pub fn period_key(&self, dt: DateTime<Utc>) -> String {
        match self {
            StrategyHorizon::Daily => dt.format("%Y-%m-%d").to_string(),
            StrategyHorizon::Weekly => {
                let iso = dt.iso_week();
                format!("{}-W{:02}", iso.year(), iso.week())
            }
            StrategyHorizon::Monthly => dt.format("%Y-%m").to_string(),
            StrategyHorizon::Quarterly => {
                let q = ((dt.month() - 1) / 3) + 1;
                format!("{}-Q{}", dt.year(), q)
            }
        }
    }
}

impl fmt::Display for StrategyHorizon {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{} ({})", self.label_ko(), self.as_str())
    }
}

/// Kind of advisory action suggested for manual user execution.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ActionKind {
    Buy,
    Sell,
    Rebalance,
    Hold,
    FxConvert,
    Watch,
}

impl ActionKind {
    pub fn as_str(&self) -> &'static str {
        match self {
            ActionKind::Buy => "buy",
            ActionKind::Sell => "sell",
            ActionKind::Rebalance => "rebalance",
            ActionKind::Hold => "hold",
            ActionKind::FxConvert => "fx_convert",
            ActionKind::Watch => "watch",
        }
    }
}

/// Execution status tracked by the user (and later usable by an optional auto-execution module).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ActionStatus {
    Pending,
    Completed,
    Skipped,
}

impl ActionStatus {
    pub fn as_str(&self) -> &'static str {
        match self {
            ActionStatus::Pending => "pending",
            ActionStatus::Completed => "completed",
            ActionStatus::Skipped => "skipped",
        }
    }
}

/// Priority level of an action item.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ActionPriority {
    High,
    Medium,
    Low,
}

impl ActionPriority {
    pub fn as_str(&self) -> &'static str {
        match self {
            ActionPriority::High => "high",
            ActionPriority::Medium => "medium",
            ActionPriority::Low => "low",
        }
    }
}

/// Normalized action item produced by the AI strategy engine for manual execution.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct StrategyAction {
    pub id: Uuid,
    pub horizon: StrategyHorizon,
    pub track: Option<Track>,
    pub symbol: Option<String>,
    pub action_kind: ActionKind,
    pub suggested_amount_krw: Option<Decimal>,
    pub suggested_amount_usd: Option<Decimal>,
    pub rationale: String,
    pub priority: ActionPriority,
    pub status: ActionStatus,
    pub user_note: Option<String>,
}

/// Persisted strategy report generated by Claude for a specific horizon.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct StrategyReport {
    pub id: Uuid,
    pub horizon: StrategyHorizon,
    pub period_key: String,
    pub created_at: DateTime<Utc>,
    pub model_used: String,
    pub input_tokens: u64,
    pub output_tokens: u64,
    pub summary: String,
    pub integrated_analysis: String,
    pub track_a_analysis: String,
    pub track_b_analysis: String,
    pub fx_guidance: String,
    pub risk_alerts: Vec<String>,
    pub actions: Vec<StrategyAction>,
    pub raw_markdown: String,
}
