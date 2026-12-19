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

/// Read state of one currency's cash buying power inside a snapshot.
///
/// A currency whose lookup failed is stored by leaving its entry out, so the stored JSON keeps the
/// shape older builds can read. Consumers go through this type (or [`PortfolioSnapshot::cash_for`])
/// and never see the storage form, so it can later become an explicit per-item status.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CashStatus {
    /// Exactly one entry was fetched. A real zero balance is `Known(0)`.
    Known(Decimal),
    /// No entry: the lookup or its parsing failed.
    Missing,
    /// More than one entry for the currency: ambiguous, treated as missing.
    Duplicate,
}

impl CashStatus {
    pub fn value(self) -> Option<Decimal> {
        match self {
            CashStatus::Known(v) => Some(v),
            CashStatus::Missing | CashStatus::Duplicate => None,
        }
    }
}

/// Which provider produced a snapshot. Set by the provider itself, never inferred from the
/// account number or sequence.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum DataSource {
    Live,
    Mock,
}

impl DataSource {
    /// The value stored in `payload_json` (`$.source`).
    pub fn as_str(self) -> &'static str {
        match self {
            DataSource::Live => "live",
            DataSource::Mock => "mock",
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            DataSource::Live => "LIVE",
            DataSource::Mock => "MOCK",
        }
    }
}

/// Where a USD/KRW rate came from.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum FxSource {
    /// Read from the exchange-rate API (or the mock provider's equivalent response).
    Fetched,
    /// The lookup failed or was unusable, so a configured/default rate was substituted.
    ConfigFallback,
    /// Not recorded: rows stored before this field existed. Treated as not fetched.
    #[default]
    Unknown,
}

impl FxSource {
    pub fn is_fetched(self) -> bool {
        self == FxSource::Fetched
    }

    pub fn label_ko(self) -> &'static str {
        match self {
            FxSource::Fetched => "조회값",
            FxSource::ConfigFallback => "대체값(기본 환율)",
            FxSource::Unknown => "출처 미상(이전 기록)",
        }
    }
}

/// A USD/KRW rate together with where it came from.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct FxRate {
    pub value: Decimal,
    pub source: FxSource,
}

impl FxRate {
    pub fn fetched(value: Decimal) -> Self {
        Self {
            value,
            source: FxSource::Fetched,
        }
    }

    pub fn fallback(value: Decimal) -> Self {
        Self {
            value,
            source: FxSource::ConfigFallback,
        }
    }
}

/// Settlement currencies whose cash buying power a snapshot is expected to carry.
pub const CASH_CURRENCIES: [Currency; 2] = [Currency::Krw, Currency::Usd];

/// Point-in-time snapshot of the user's Toss Securities account.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PortfolioSnapshot {
    pub id: Uuid,
    pub captured_at: DateTime<Utc>,
    pub account_seq: i64,
    pub account_no_masked: String,
    /// Provider that produced the snapshot. Rows stored before this field existed read as `None`
    /// and are returned by neither LIVE nor MOCK lookups.
    #[serde(default)]
    pub source: Option<DataSource>,
    pub fx_usd_krw: Decimal,
    /// Always written for new rows; rows stored before it existed read as `Unknown`.
    #[serde(default)]
    pub fx_source: FxSource,
    pub holdings: Vec<Holding>,
    /// Private so every reader goes through [`PortfolioSnapshot::cash_status`].
    cash: Vec<CashBalance>,
}

impl PortfolioSnapshot {
    /// Builds a snapshot. Pass only the cash entries that were actually fetched; leave a currency
    /// out when its lookup failed.
    pub fn new(
        id: Uuid,
        captured_at: DateTime<Utc>,
        account_seq: i64,
        account_no_masked: String,
        fx: FxRate,
        holdings: Vec<Holding>,
        cash: Vec<CashBalance>,
    ) -> Self {
        Self {
            id,
            captured_at,
            account_seq,
            account_no_masked,
            source: None,
            fx_usd_krw: fx.value,
            fx_source: fx.source,
            holdings,
            cash,
        }
    }

    /// Stamps the provider that produced this snapshot.
    pub fn with_source(mut self, source: DataSource) -> Self {
        self.source = Some(source);
        self
    }

    pub fn cash_status(&self, currency: Currency) -> CashStatus {
        let mut found = self.cash.iter().filter(|c| c.currency == currency);
        match (found.next(), found.next()) {
            (None, _) => CashStatus::Missing,
            (Some(c), None) => CashStatus::Known(c.buying_power),
            (Some(_), Some(_)) => CashStatus::Duplicate,
        }
    }

    /// Cash buying power for `currency`, or `None` when it is missing or ambiguous.
    pub fn cash_for(&self, currency: Currency) -> Option<Decimal> {
        self.cash_status(currency).value()
    }

    /// True when every settlement currency has exactly one fetched cash entry.
    pub fn cash_complete(&self) -> bool {
        CASH_CURRENCIES
            .iter()
            .all(|c| matches!(self.cash_status(*c), CashStatus::Known(_)))
    }

    /// True when cash is complete and the FX rate was fetched (a usable comparison base).
    pub fn is_complete(&self) -> bool {
        self.cash_complete() && self.fx_source.is_fetched() && self.fx_usd_krw > Decimal::ZERO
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

/// Specialized investment agent role routed to an appropriate Claude model tier.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum AgentRole {
    QuarterlyCio,
    MonthlyAllocator,
    WeeklyReviewer,
    DailyDesk,
    AdvisorChat,
    ClassifierSummarizer,
}

impl AgentRole {
    pub const ALL: [AgentRole; 6] = [
        AgentRole::QuarterlyCio,
        AgentRole::MonthlyAllocator,
        AgentRole::WeeklyReviewer,
        AgentRole::DailyDesk,
        AgentRole::AdvisorChat,
        AgentRole::ClassifierSummarizer,
    ];

    pub fn from_horizon(horizon: StrategyHorizon) -> Self {
        match horizon {
            StrategyHorizon::Quarterly => AgentRole::QuarterlyCio,
            StrategyHorizon::Monthly => AgentRole::MonthlyAllocator,
            StrategyHorizon::Weekly => AgentRole::WeeklyReviewer,
            StrategyHorizon::Daily => AgentRole::DailyDesk,
        }
    }

    pub fn as_str(&self) -> &'static str {
        match self {
            AgentRole::QuarterlyCio => "quarterly_cio",
            AgentRole::MonthlyAllocator => "monthly_allocator",
            AgentRole::WeeklyReviewer => "weekly_reviewer",
            AgentRole::DailyDesk => "daily_desk",
            AgentRole::AdvisorChat => "advisor_chat",
            AgentRole::ClassifierSummarizer => "classifier_summarizer",
        }
    }

    pub fn is_subagent(&self) -> bool {
        matches!(self, AgentRole::ClassifierSummarizer)
    }

    pub fn label_ko(&self) -> &'static str {
        match self {
            AgentRole::QuarterlyCio => "분기 CIO",
            AgentRole::MonthlyAllocator => "월간 자산배분가",
            AgentRole::WeeklyReviewer => "주간 리스크 매니저",
            AgentRole::DailyDesk => "일간 데스크",
            AgentRole::AdvisorChat => "대화형 어드바이저",
            AgentRole::ClassifierSummarizer => "서브에이전트 (사전분석·분류)",
        }
    }

    pub fn description_ko(&self) -> &'static str {
        match self {
            AgentRole::QuarterlyCio => "분기 Track A↔B 목표 비중, IPS 및 핵심 투자 논리 재평가",
            AgentRole::MonthlyAllocator => "월 적립금 Track A/B 배분액 산출 및 리밸런싱 우선순위",
            AgentRole::WeeklyReviewer => "주간 성과·환차익 기여도, 종목 편중 및 차주 대응",
            AgentRole::DailyDesk => "KR+US 장 통합 데일리 브리핑 및 오늘의 직접 매매 체크리스트",
            AgentRole::AdvisorChat => "현재 2-Track 포트폴리오·활성 전략 기반 실시간 Q&A",
            AgentRole::ClassifierSummarizer => {
                "메인 전략 분석 전 사전 리스크·환노출 점검 및 분류/압축 (Claude · OpenAI GPT 모두 지원, Gemini 제외)"
            }
        }
    }
}

impl fmt::Display for AgentRole {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{} ({})", self.label_ko(), self.as_str())
    }
}

/// Reasoning effort level passed to Claude (`output_config.effort` when supported).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum EffortLevel {
    Low,
    Medium,
    High,
    Max,
}

impl EffortLevel {
    pub fn as_str(&self) -> &'static str {
        match self {
            EffortLevel::Low => "low",
            EffortLevel::Medium => "medium",
            EffortLevel::High => "high",
            EffortLevel::Max => "max",
        }
    }

    pub fn label_ko(&self) -> &'static str {
        match self {
            EffortLevel::Low => "Low (빠름)",
            EffortLevel::Medium => "Medium (표준)",
            EffortLevel::High => "High (심층)",
            EffortLevel::Max => "Max (최고 추론)",
        }
    }

    pub fn next(&self) -> Self {
        match self {
            EffortLevel::Low => EffortLevel::Medium,
            EffortLevel::Medium => EffortLevel::High,
            EffortLevel::High => EffortLevel::Max,
            EffortLevel::Max => EffortLevel::Low,
        }
    }
}

/// One-click routing presets balancing cost, latency, and reasoning depth.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum AgentPreset {
    Max,
    Balanced,
    Saver,
}

impl AgentPreset {
    pub fn as_str(&self) -> &'static str {
        match self {
            AgentPreset::Max => "max",
            AgentPreset::Balanced => "balanced",
            AgentPreset::Saver => "saver",
        }
    }

    pub fn label_ko(&self) -> &'static str {
        match self {
            AgentPreset::Max => "최고 성능 (Max)",
            AgentPreset::Balanced => "균형형 (Balanced)",
            AgentPreset::Saver => "절약·고속형 (Saver)",
        }
    }
}

/// LLM provider backing an `AgentProfile`.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum LlmProvider {
    #[default]
    AnthropicClaude,
    OpenAiGpt,
}

impl LlmProvider {
    pub fn label_ko(&self) -> &'static str {
        match self {
            LlmProvider::AnthropicClaude => "Anthropic Claude",
            LlmProvider::OpenAiGpt => "OpenAI GPT",
        }
    }
}

/// Infers the LLM provider from a model ID (`claude*` -> Anthropic Claude, otherwise OpenAI GPT).
pub fn infer_provider_for_model(model_id: &str) -> LlmProvider {
    if model_id.trim().to_lowercase().contains("claude") {
        LlmProvider::AnthropicClaude
    } else {
        LlmProvider::OpenAiGpt
    }
}

/// Validates subagent models: allows both Anthropic Claude and OpenAI GPT/reasoning models,
/// while excluding Gemini and empty strings.
pub fn is_allowed_subagent_model(model_id: &str) -> Result<(), String> {
    let trimmed = model_id.trim();
    if trimmed.is_empty() {
        return Err("서브에이전트 모델 ID는 비어 있을 수 없습니다.".to_string());
    }
    let lower = trimmed.to_lowercase();
    if lower.contains("gemini") {
        return Err(format!(
            "서브에이전트는 Gemini 계열 모델을 사용할 수 없습니다 (입력됨: '{trimmed}'). Anthropic Claude 또는 OpenAI GPT 계열을 지정하세요."
        ));
    }
    Ok(())
}

/// Model metadata returned by `/v1/models` or curated defaults.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ClaudeModelInfo {
    pub id: String,
    #[serde(default)]
    pub display_name: String,
    #[serde(default)]
    pub created_at: Option<String>,
}

/// Per-role LLM execution configuration.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AgentProfile {
    pub role: AgentRole,
    #[serde(default)]
    pub provider: LlmProvider,
    pub model_id: String,
    pub effort: EffortLevel,
    pub max_tokens: u32,
    #[serde(default)]
    pub custom_instruction: Option<String>,
}

/// Persisted multi-agent routing configuration across all 6 investment roles.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AgentRoutingPolicy {
    pub active_preset: Option<AgentPreset>,
    pub profiles: Vec<AgentProfile>,
}

impl Default for AgentRoutingPolicy {
    fn default() -> Self {
        Self::from_preset(AgentPreset::Balanced)
    }
}

impl AgentRoutingPolicy {
    /// Curated default model catalog covering current Claude tiers.
    pub fn curated_default_models() -> Vec<ClaudeModelInfo> {
        vec![
            ClaudeModelInfo {
                id: "claude-fable-5-2".to_string(),
                display_name: "Claude Fable 5.2 (Top Reasoning)".to_string(),
                created_at: None,
            },
            ClaudeModelInfo {
                id: "claude-opus-5-5".to_string(),
                display_name: "Claude Opus 5.5".to_string(),
                created_at: None,
            },
            ClaudeModelInfo {
                id: "claude-sonnet-5-5".to_string(),
                display_name: "Claude Sonnet 5.5".to_string(),
                created_at: None,
            },
            ClaudeModelInfo {
                id: "claude-haiku-5-5".to_string(),
                display_name: "Claude Haiku 5.5".to_string(),
                created_at: None,
            },
            ClaudeModelInfo {
                id: "claude-opus-4-6".to_string(),
                display_name: "Claude Opus 4.6".to_string(),
                created_at: None,
            },
            ClaudeModelInfo {
                id: "claude-sonnet-4-6".to_string(),
                display_name: "Claude Sonnet 4.6".to_string(),
                created_at: None,
            },
        ]
    }

    /// Curated default OpenAI GPT models for subagent tasks (strictly excluding Claude/Gemini).
    pub fn curated_default_gpt_models() -> Vec<ClaudeModelInfo> {
        vec![
            ClaudeModelInfo {
                id: "gpt-6.1-terra".to_string(),
                display_name: "GPT-6.1 Terra (빠른 추론·서브에이전트 권장)".to_string(),
                created_at: None,
            },
            ClaudeModelInfo {
                id: "gpt-6-luna".to_string(),
                display_name: "GPT-6 Luna (초고속·경량 분류)".to_string(),
                created_at: None,
            },
            ClaudeModelInfo {
                id: "gpt-6.2-sol".to_string(),
                display_name: "GPT-6.2 Sol (균형형)".to_string(),
                created_at: None,
            },
            ClaudeModelInfo {
                id: "gpt-5.4-nano".to_string(),
                display_name: "GPT-5.4 Nano (레거시 경량)".to_string(),
                created_at: None,
            },
        ]
    }

    pub fn from_preset(preset: AgentPreset) -> Self {
        Self::from_preset_with_catalogs(
            preset,
            &Self::curated_default_models(),
            &Self::curated_default_gpt_models(),
        )
    }

    /// Builds a preset policy using a Claude catalog and default GPT subagent catalog.
    pub fn from_preset_with_catalog(preset: AgentPreset, catalog: &[ClaudeModelInfo]) -> Self {
        Self::from_preset_with_catalogs(preset, catalog, &Self::curated_default_gpt_models())
    }

    /// Builds a preset policy by resolving Claude tiers against `claude_catalog` and
    /// subagent (`ClassifierSummarizer`) against `claude_catalog` / `gpt_catalog` (never Gemini).
    pub fn from_preset_with_catalogs(
        preset: AgentPreset,
        claude_catalog: &[ClaudeModelInfo],
        gpt_catalog: &[ClaudeModelInfo],
    ) -> Self {
        let pick_tier = |catalog: &[ClaudeModelInfo], prefixes: &[&str], fallback: &str| -> String {
            for prefix in prefixes {
                if let Some(found) = catalog
                    .iter()
                    .find(|m| m.id.to_lowercase().contains(prefix))
                {
                    return found.id.clone();
                }
            }
            fallback.to_string()
        };

        let pick_gpt = |prefixes: &[&str]| -> Option<String> {
            for prefix in prefixes {
                if let Some(found) = gpt_catalog.iter().find(|m| {
                    let lower = m.id.to_lowercase();
                    !lower.contains("claude")
                        && lower.contains(prefix)
                        && is_allowed_subagent_model(&m.id).is_ok()
                }) {
                    return Some(found.id.clone());
                }
            }
            gpt_catalog
                .iter()
                .find(|m| {
                    !m.id.to_lowercase().contains("claude")
                        && is_allowed_subagent_model(&m.id).is_ok()
                })
                .map(|m| m.id.clone())
        };

        let fable = pick_tier(claude_catalog, &["claude-fable", "fable"], "claude-opus-5-5");
        let opus = pick_tier(claude_catalog, &["claude-opus-5", "claude-opus"], "claude-opus-5-5");
        let sonnet = pick_tier(
            claude_catalog,
            &["claude-sonnet-5", "claude-sonnet"],
            "claude-sonnet-5-5",
        );
        let haiku = pick_tier(
            claude_catalog,
            &["claude-haiku-5", "claude-haiku"],
            "claude-haiku-5-5",
        );

        let gpt_fast = pick_gpt(&["gpt-6-luna", "gpt-5.4-nano", "nano", "mini"]);

        let profiles = match preset {
            AgentPreset::Max => vec![
                AgentProfile {
                    role: AgentRole::QuarterlyCio,
                    provider: LlmProvider::AnthropicClaude,
                    model_id: if claude_catalog.iter().any(|m| m.id.contains("fable")) {
                        fable
                    } else {
                        opus.clone()
                    },
                    effort: EffortLevel::High,
                    max_tokens: 4096,
                    custom_instruction: None,
                },
                AgentProfile {
                    role: AgentRole::MonthlyAllocator,
                    provider: LlmProvider::AnthropicClaude,
                    model_id: opus.clone(),
                    effort: EffortLevel::High,
                    max_tokens: 4096,
                    custom_instruction: None,
                },
                AgentProfile {
                    role: AgentRole::WeeklyReviewer,
                    provider: LlmProvider::AnthropicClaude,
                    model_id: opus,
                    effort: EffortLevel::Medium,
                    max_tokens: 4096,
                    custom_instruction: None,
                },
                AgentProfile {
                    role: AgentRole::DailyDesk,
                    provider: LlmProvider::AnthropicClaude,
                    model_id: sonnet.clone(),
                    effort: EffortLevel::Medium,
                    max_tokens: 4096,
                    custom_instruction: None,
                },
                AgentProfile {
                    role: AgentRole::AdvisorChat,
                    provider: LlmProvider::AnthropicClaude,
                    model_id: sonnet.clone(),
                    effort: EffortLevel::Low,
                    max_tokens: 2048,
                    custom_instruction: None,
                },
                AgentProfile {
                    role: AgentRole::ClassifierSummarizer,
                    provider: LlmProvider::AnthropicClaude,
                    model_id: sonnet,
                    effort: EffortLevel::Medium,
                    max_tokens: 1536,
                    custom_instruction: None,
                },
            ],
            AgentPreset::Balanced => vec![
                AgentProfile {
                    role: AgentRole::QuarterlyCio,
                    provider: LlmProvider::AnthropicClaude,
                    model_id: opus.clone(),
                    effort: EffortLevel::High,
                    max_tokens: 4096,
                    custom_instruction: None,
                },
                AgentProfile {
                    role: AgentRole::MonthlyAllocator,
                    provider: LlmProvider::AnthropicClaude,
                    model_id: opus,
                    effort: EffortLevel::High,
                    max_tokens: 4096,
                    custom_instruction: None,
                },
                AgentProfile {
                    role: AgentRole::WeeklyReviewer,
                    provider: LlmProvider::AnthropicClaude,
                    model_id: sonnet.clone(),
                    effort: EffortLevel::Medium,
                    max_tokens: 4096,
                    custom_instruction: None,
                },
                AgentProfile {
                    role: AgentRole::DailyDesk,
                    provider: LlmProvider::AnthropicClaude,
                    model_id: sonnet.clone(),
                    effort: EffortLevel::Medium,
                    max_tokens: 4096,
                    custom_instruction: None,
                },
                AgentProfile {
                    role: AgentRole::AdvisorChat,
                    provider: LlmProvider::AnthropicClaude,
                    model_id: sonnet,
                    effort: EffortLevel::Low,
                    max_tokens: 2048,
                    custom_instruction: None,
                },
                AgentProfile {
                    role: AgentRole::ClassifierSummarizer,
                    provider: LlmProvider::AnthropicClaude,
                    model_id: haiku,
                    effort: EffortLevel::Low,
                    max_tokens: 1200,
                    custom_instruction: None,
                },
            ],
            AgentPreset::Saver => {
                let (sub_provider, sub_model) = match gpt_fast {
                    Some(gpt_id) => (LlmProvider::OpenAiGpt, gpt_id),
                    None => (LlmProvider::AnthropicClaude, haiku.clone()),
                };
                vec![
                    AgentProfile {
                        role: AgentRole::QuarterlyCio,
                        provider: LlmProvider::AnthropicClaude,
                        model_id: sonnet.clone(),
                        effort: EffortLevel::Medium,
                        max_tokens: 4096,
                        custom_instruction: None,
                    },
                    AgentProfile {
                        role: AgentRole::MonthlyAllocator,
                        provider: LlmProvider::AnthropicClaude,
                        model_id: sonnet,
                        effort: EffortLevel::Medium,
                        max_tokens: 4096,
                        custom_instruction: None,
                    },
                    AgentProfile {
                        role: AgentRole::WeeklyReviewer,
                        provider: LlmProvider::AnthropicClaude,
                        model_id: haiku.clone(),
                        effort: EffortLevel::Low,
                        max_tokens: 3072,
                        custom_instruction: None,
                    },
                    AgentProfile {
                        role: AgentRole::DailyDesk,
                        provider: LlmProvider::AnthropicClaude,
                        model_id: haiku.clone(),
                        effort: EffortLevel::Low,
                        max_tokens: 3072,
                        custom_instruction: None,
                    },
                    AgentProfile {
                        role: AgentRole::AdvisorChat,
                        provider: LlmProvider::AnthropicClaude,
                        model_id: haiku,
                        effort: EffortLevel::Low,
                        max_tokens: 2048,
                        custom_instruction: None,
                    },
                    AgentProfile {
                        role: AgentRole::ClassifierSummarizer,
                        provider: sub_provider,
                        model_id: sub_model,
                        effort: EffortLevel::Low,
                        max_tokens: 1024,
                        custom_instruction: None,
                    },
                ]
            }
        };

        Self {
            active_preset: Some(preset),
            profiles,
        }
    }

    pub fn profile_for(&self, role: AgentRole) -> AgentProfile {
        self.profiles
            .iter()
            .find(|p| p.role == role)
            .cloned()
            .unwrap_or_else(|| {
                Self::default()
                    .profiles
                    .into_iter()
                    .find(|p| p.role == role)
                    .expect("default profile for role")
            })
    }

    /// Ensures persisted subagent profiles avoid disallowed models (Gemini/empty)
    /// and keeps each role's `provider` synchronized with its `model_id`.
    pub fn sanitize_subagent_roles(&mut self) {
        for p in &mut self.profiles {
            if p.role.is_subagent() {
                if is_allowed_subagent_model(&p.model_id).is_err() {
                    p.model_id = "claude-haiku-5-5".to_string();
                    p.provider = LlmProvider::AnthropicClaude;
                } else {
                    p.provider = infer_provider_for_model(&p.model_id);
                }
            } else {
                p.provider = LlmProvider::AnthropicClaude;
            }
        }
    }

    pub fn try_set_profile_model(
        &mut self,
        role: AgentRole,
        model_id: String,
    ) -> Result<(), String> {
        if role.is_subagent() {
            is_allowed_subagent_model(&model_id)?;
        }
        self.active_preset = None;
        let provider = if role.is_subagent() {
            infer_provider_for_model(&model_id)
        } else {
            LlmProvider::AnthropicClaude
        };
        if let Some(p) = self.profiles.iter_mut().find(|p| p.role == role) {
            p.provider = provider;
            p.model_id = model_id;
        } else {
            let mut p = self.profile_for(role);
            p.provider = provider;
            p.model_id = model_id;
            self.profiles.push(p);
        }
        Ok(())
    }

    pub fn set_profile_model(&mut self, role: AgentRole, model_id: String) {
        let _ = self.try_set_profile_model(role, model_id);
    }

    pub fn set_profile_effort(&mut self, role: AgentRole, effort: EffortLevel) {
        self.active_preset = None;
        if let Some(p) = self.profiles.iter_mut().find(|p| p.role == role) {
            p.effort = effort;
        } else {
            let mut p = self.profile_for(role);
            p.effort = effort;
            self.profiles.push(p);
        }
    }

    pub fn cycle_profile_effort(&mut self, role: AgentRole) -> EffortLevel {
        let next = self.profile_for(role).effort.next();
        self.set_profile_effort(role, next);
        next
    }
}

/// Application light/dark/system theme preference.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ThemePreference {
    #[default]
    Light,
    System,
    Dark,
}

impl ThemePreference {
    pub fn as_str(&self) -> &'static str {
        match self {
            ThemePreference::Light => "light",
            ThemePreference::System => "system",
            ThemePreference::Dark => "dark",
        }
    }

    pub fn from_str_lossy(raw: &str) -> Self {
        match raw.trim().to_ascii_lowercase().as_str() {
            "system" => ThemePreference::System,
            "dark" => ThemePreference::Dark,
            _ => ThemePreference::Light,
        }
    }

    pub fn label_ko(&self) -> &'static str {
        match self {
            ThemePreference::Light => "라이트",
            ThemePreference::System => "시스템",
            ThemePreference::Dark => "다크",
        }
    }

    pub fn next(&self) -> Self {
        match self {
            ThemePreference::Light => ThemePreference::System,
            ThemePreference::System => ThemePreference::Dark,
            ThemePreference::Dark => ThemePreference::Light,
        }
    }
}

/// Up/down semantic colors across charts, KPIs, and position tables.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum MarketColorMode {
    #[default]
    Korea,
    Global,
}

impl MarketColorMode {
    pub fn as_str(&self) -> &'static str {
        match self {
            MarketColorMode::Korea => "korea",
            MarketColorMode::Global => "global",
        }
    }

    pub fn from_str_lossy(raw: &str) -> Self {
        match raw.trim().to_ascii_lowercase().as_str() {
            "global" => MarketColorMode::Global,
            _ => MarketColorMode::Korea,
        }
    }

    pub fn label_ko(&self) -> &'static str {
        match self {
            MarketColorMode::Korea => "한국식 (상승 빨강 · 하락 파랑)",
            MarketColorMode::Global => "글로벌 (상승 초록 · 하락 빨강)",
        }
    }

    pub fn short_label_ko(&self) -> &'static str {
        match self {
            MarketColorMode::Korea => "한국식",
            MarketColorMode::Global => "글로벌",
        }
    }

    pub fn is_red_up(&self) -> bool {
        matches!(self, MarketColorMode::Korea)
    }
}

/// Workspace visual density for tables, charts, and controls.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum UiDensity {
    Compact,
    #[default]
    Standard,
    Comfortable,
}

impl UiDensity {
    pub fn as_str(&self) -> &'static str {
        match self {
            UiDensity::Compact => "compact",
            UiDensity::Standard => "standard",
            UiDensity::Comfortable => "comfortable",
        }
    }

    pub fn from_str_lossy(raw: &str) -> Self {
        match raw.trim().to_ascii_lowercase().as_str() {
            "compact" => UiDensity::Compact,
            "comfortable" => UiDensity::Comfortable,
            _ => UiDensity::Standard,
        }
    }

    pub fn label_ko(&self) -> &'static str {
        match self {
            UiDensity::Compact => "컴팩트",
            UiDensity::Standard => "표준",
            UiDensity::Comfortable => "여유",
        }
    }
}

/// Conversation scope for the persistent right-side AI Side Panel (`PerView` vs `Shared`).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SidePanelScope {
    #[default]
    PerView,
    Shared,
}

impl SidePanelScope {
    pub fn as_str(&self) -> &'static str {
        match self {
            SidePanelScope::PerView => "per_view",
            SidePanelScope::Shared => "shared",
        }
    }

    pub fn from_str_lossy(raw: &str) -> Self {
        match raw.trim().to_ascii_lowercase().as_str() {
            "shared" => SidePanelScope::Shared,
            _ => SidePanelScope::PerView,
        }
    }

    pub fn label_ko(&self) -> &'static str {
        match self {
            SidePanelScope::PerView => "현재 화면",
            SidePanelScope::Shared => "공유",
        }
    }
}

fn default_true() -> bool {
    true
}

/// Persisted UI/UX theme, market color, density, and shell layout preferences.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct UiPreferences {
    #[serde(default)]
    pub theme: ThemePreference,
    #[serde(default)]
    pub market_color: MarketColorMode,
    #[serde(default)]
    pub density: UiDensity,
    #[serde(default)]
    pub high_contrast: bool,
    #[serde(default)]
    pub color_blind_safe: bool,
    #[serde(default)]
    pub sidebar_collapsed: bool,
    #[serde(default = "default_true")]
    pub side_panel_open: bool,
    #[serde(default)]
    pub side_panel_scope: SidePanelScope,
}

impl Default for UiPreferences {
    fn default() -> Self {
        Self {
            theme: ThemePreference::Light,
            market_color: MarketColorMode::Korea,
            density: UiDensity::Standard,
            high_contrast: false,
            color_blind_safe: false,
            sidebar_collapsed: false,
            side_panel_open: true,
            side_panel_scope: SidePanelScope::PerView,
        }
    }
}

/// User-tracked watchlist security stored locally in SQLite.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct WatchlistItem {
    pub symbol: String,
    pub name: String,
    pub track: Track,
    pub note: Option<String>,
    pub added_at: DateTime<Utc>,
}

/// Execution mode for the AI Side Panel (`Chat` vs `Task`).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SidePanelMode {
    #[default]
    Chat,
    Task,
}

impl SidePanelMode {
    pub fn as_str(&self) -> &'static str {
        match self {
            SidePanelMode::Chat => "chat",
            SidePanelMode::Task => "task",
        }
    }

    pub fn from_str_lossy(raw: &str) -> Self {
        match raw.trim().to_ascii_lowercase().as_str() {
            "task" => SidePanelMode::Task,
            _ => SidePanelMode::Chat,
        }
    }

    pub fn label_ko(&self) -> &'static str {
        match self {
            SidePanelMode::Chat => "Chat",
            SidePanelMode::Task => "Task",
        }
    }
}

/// Structured Read-Only action proposal parsed from a `Task` mode assistant reply.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct InlineActionProposal {
    pub id: Uuid,
    pub track: Option<Track>,
    pub symbol: Option<String>,
    pub action_kind: ActionKind,
    pub suggested_amount_krw: Option<Decimal>,
    pub suggested_amount_usd: Option<Decimal>,
    pub rationale: String,
    pub priority: ActionPriority,
    pub status: ActionStatus,
    #[serde(default)]
    pub saved_to_checklist: bool,
}

impl InlineActionProposal {
    pub fn to_strategy_action(&self, horizon: StrategyHorizon) -> StrategyAction {
        StrategyAction {
            id: self.id,
            horizon,
            track: self.track,
            symbol: self.symbol.clone(),
            action_kind: self.action_kind,
            suggested_amount_krw: self.suggested_amount_krw,
            suggested_amount_usd: self.suggested_amount_usd,
            rationale: self.rationale.clone(),
            priority: self.priority,
            status: self.status,
            user_note: Some("AI Side Panel Task 제안".to_string()),
        }
    }
}

/// Persisted message inside a `Per-View` or `Shared` AI Side Panel thread.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ChatMessage {
    pub role: String,
    pub content: String,
    #[serde(default)]
    pub mode: SidePanelMode,
    #[serde(default)]
    pub context_labels: Vec<String>,
    #[serde(default)]
    pub proposals: Vec<InlineActionProposal>,
}

/// Category for user-editable Markdown `InvestmentMemory` notes.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum MemoryCategory {
    #[default]
    Principles,
    Thesis,
    Journal,
    Custom,
}

impl MemoryCategory {
    pub fn as_str(&self) -> &'static str {
        match self {
            MemoryCategory::Principles => "principles",
            MemoryCategory::Thesis => "thesis",
            MemoryCategory::Journal => "journal",
            MemoryCategory::Custom => "custom",
        }
    }

    pub fn from_str_lossy(raw: &str) -> Self {
        match raw.trim().to_ascii_lowercase().as_str() {
            "principles" => MemoryCategory::Principles,
            "thesis" => MemoryCategory::Thesis,
            "journal" => MemoryCategory::Journal,
            "custom" => MemoryCategory::Custom,
            _ => MemoryCategory::Custom,
        }
    }

    pub fn label_ko(&self) -> &'static str {
        match self {
            MemoryCategory::Principles => "투자 원칙",
            MemoryCategory::Thesis => "종목 논리",
            MemoryCategory::Journal => "매매 복기",
            MemoryCategory::Custom => "자유 메모",
        }
    }
}

/// Locally editable Markdown investment memory shared with PBai's AI agents.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct InvestmentMemory {
    pub id: Uuid,
    pub slug: String,
    pub title: String,
    #[serde(default)]
    pub category: MemoryCategory,
    #[serde(default)]
    pub symbol: Option<String>,
    pub content_md: String,
    #[serde(default = "default_true")]
    pub enabled: bool,
    pub updated_at: DateTime<Utc>,
}

impl InvestmentMemory {
    pub fn sanitize_slug(raw: &str) -> String {
        let mut out = String::new();
        let mut last_dash = false;
        for ch in raw.trim().chars() {
            if ch.is_ascii_alphanumeric() {
                out.push(ch.to_ascii_lowercase());
                last_dash = false;
            } else if matches!(ch, '-' | '_' | ' ') || !ch.is_ascii() {
                if !out.is_empty() && !last_dash {
                    out.push('-');
                    last_dash = true;
                }
            }
        }
        let trimmed = out.trim_matches('-').to_string();
        if trimmed.is_empty() {
            format!("note-{}", &Uuid::new_v4().to_string()[..8])
        } else {
            trimmed
        }
    }

    pub fn default_seed_notes(now: DateTime<Utc>) -> Vec<Self> {
        vec![
            Self {
                id: Uuid::new_v4(),
                slug: "principles".to_string(),
                title: "투자 원칙 & 금기사항".to_string(),
                category: MemoryCategory::Principles,
                symbol: None,
                content_md: "# 투자 원칙 & 금기사항\n\n- 신규 적립금은 가급적 Cash-First로 배분하고 불필요한 매도는 최소화합니다.\n- 국내 상장 해외ETF(Track A)와 미국 직접 ETF(Track B)의 실질 기초자산 중복을 항상 점검합니다.\n- 레버리지·인버스 단기 추격 매수는 원칙적으로 지양합니다.".to_string(),
                enabled: true,
                updated_at: now,
            },
            Self {
                id: Uuid::new_v4(),
                slug: "thesis".to_string(),
                title: "종목별 투자 논리 (Thesis)".to_string(),
                category: MemoryCategory::Thesis,
                symbol: None,
                content_md: "# 종목별 투자 논리 (Thesis)\n\n- 미국 지수 ETF (S&P500 / 나스닥100): 장기 코어 자산으로 유지합니다.\n- 환율(USD/KRW) 급등 시 Track A 원화 자산 및 환헤지(H) 비중 점검을 우선합니다.".to_string(),
                enabled: true,
                updated_at: now,
            },
            Self {
                id: Uuid::new_v4(),
                slug: "journal".to_string(),
                title: "매매 복기 & AI 인사이트".to_string(),
                category: MemoryCategory::Journal,
                symbol: None,
                content_md: "# 매매 복기 & AI 인사이트\n\n- Side Panel에서 [메모리에 저장]을 누르면 핵심 전략 인사이트가 이곳에 누적됩니다.".to_string(),
                enabled: true,
                updated_at: now,
            },
        ]
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn effort_cycles_across_all_levels() {
        assert_eq!(EffortLevel::Low.next(), EffortLevel::Medium);
        assert_eq!(EffortLevel::Medium.next(), EffortLevel::High);
        assert_eq!(EffortLevel::High.next(), EffortLevel::Max);
        assert_eq!(EffortLevel::Max.next(), EffortLevel::Low);
    }

    #[test]
    fn resolves_presets_from_live_catalog() {
        let catalog = vec![
            ClaudeModelInfo {
                id: "claude-opus-4-6".to_string(),
                display_name: "Claude Opus 4.6".to_string(),
                created_at: None,
            },
            ClaudeModelInfo {
                id: "claude-sonnet-4-6".to_string(),
                display_name: "Claude Sonnet 4.6".to_string(),
                created_at: None,
            },
            ClaudeModelInfo {
                id: "claude-haiku-4-5".to_string(),
                display_name: "Claude Haiku 4.5".to_string(),
                created_at: None,
            },
        ];

        let max_policy = AgentRoutingPolicy::from_preset_with_catalog(AgentPreset::Max, &catalog);
        assert_eq!(
            max_policy.profile_for(AgentRole::QuarterlyCio).model_id,
            "claude-opus-4-6"
        );
        assert_eq!(
            max_policy.profile_for(AgentRole::DailyDesk).model_id,
            "claude-sonnet-4-6"
        );
        assert_eq!(
            max_policy
                .profile_for(AgentRole::ClassifierSummarizer)
                .provider,
            LlmProvider::AnthropicClaude
        );
        assert_eq!(
            max_policy
                .profile_for(AgentRole::ClassifierSummarizer)
                .model_id,
            "claude-sonnet-4-6"
        );
    }

    #[test]
    fn subagent_allows_claude_and_gpt_and_rejects_gemini() {
        assert!(is_allowed_subagent_model("gpt-6.1-terra").is_ok());
        assert!(is_allowed_subagent_model("gpt-6-luna").is_ok());
        assert!(is_allowed_subagent_model("claude-haiku-5-5").is_ok());
        assert!(is_allowed_subagent_model("claude-sonnet-5-5").is_ok());
        assert!(is_allowed_subagent_model("gemini-2.5-flash").is_err());
        assert!(is_allowed_subagent_model("   ").is_err());

        let mut policy = AgentRoutingPolicy::default();
        assert!(policy
            .try_set_profile_model(
                AgentRole::ClassifierSummarizer,
                "claude-sonnet-5-5".to_string()
            )
            .is_ok());
        assert_eq!(
            policy
                .profile_for(AgentRole::ClassifierSummarizer)
                .provider,
            LlmProvider::AnthropicClaude
        );
        assert!(policy
            .try_set_profile_model(
                AgentRole::ClassifierSummarizer,
                "gemini-pro".to_string()
            )
            .is_err());
        assert!(policy
            .try_set_profile_model(AgentRole::ClassifierSummarizer, "gpt-6-luna".to_string())
            .is_ok());
        assert_eq!(
            policy
                .profile_for(AgentRole::ClassifierSummarizer)
                .provider,
            LlmProvider::OpenAiGpt
        );
    }

    #[test]
    fn ui_preferences_default_and_conversions() {
        let def = UiPreferences::default();
        assert_eq!(def.theme, ThemePreference::Light);
        assert_eq!(def.market_color, MarketColorMode::Korea);
        assert_eq!(def.density, UiDensity::Standard);
        assert!(def.market_color.is_red_up());
        assert!(!MarketColorMode::Global.is_red_up());

        assert_eq!(ThemePreference::Light.next(), ThemePreference::System);
        assert_eq!(ThemePreference::System.next(), ThemePreference::Dark);
        assert_eq!(ThemePreference::Dark.next(), ThemePreference::Light);

        assert_eq!(ThemePreference::from_str_lossy("system"), ThemePreference::System);
        assert_eq!(ThemePreference::from_str_lossy("DARK"), ThemePreference::Dark);
        assert_eq!(ThemePreference::from_str_lossy("unknown"), ThemePreference::Light);

        assert_eq!(MarketColorMode::from_str_lossy("global"), MarketColorMode::Global);
        assert_eq!(MarketColorMode::from_str_lossy("korea"), MarketColorMode::Korea);

        assert_eq!(UiDensity::from_str_lossy("compact"), UiDensity::Compact);
        assert_eq!(UiDensity::from_str_lossy("comfortable"), UiDensity::Comfortable);
        assert_eq!(UiDensity::from_str_lossy("other"), UiDensity::Standard);

        assert!(def.side_panel_open);
        assert_eq!(def.side_panel_scope, SidePanelScope::PerView);
        assert_eq!(SidePanelScope::from_str_lossy("shared"), SidePanelScope::Shared);
        assert_eq!(SidePanelScope::from_str_lossy("per_view"), SidePanelScope::PerView);
        assert_eq!(SidePanelScope::from_str_lossy("invalid"), SidePanelScope::PerView);
    }

    #[test]
    fn memory_seeds_and_slug_sanitization() {
        let seeds = InvestmentMemory::default_seed_notes(Utc::now());
        assert_eq!(seeds.len(), 3);
        assert_eq!(seeds[0].slug, "principles");
        assert_eq!(seeds[1].slug, "thesis");
        assert_eq!(seeds[2].slug, "journal");
        assert!(seeds.iter().all(|m| m.enabled));

        assert_eq!(
            InvestmentMemory::sanitize_slug("NVDA Core Thesis 2026!"),
            "nvda-core-thesis-2026"
        );
        assert_eq!(MemoryCategory::from_str_lossy("thesis"), MemoryCategory::Thesis);
        assert_eq!(MemoryCategory::from_str_lossy("other"), MemoryCategory::Custom);
        assert_eq!(SidePanelMode::from_str_lossy("task"), SidePanelMode::Task);
    }
}
