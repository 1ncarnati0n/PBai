//! Core domain types, `.env` configuration, 2-Track asset classification,
//! and deterministic portfolio quantitative analytics for PBai.

pub mod analytics;
pub mod classifier;
pub mod config;
pub mod domain;
pub mod progress;
pub mod technicals;

pub use analytics::{
    compute_analytics, AssetClassMetric, ContributionGuidance, CurrencyExposureBreakdown,
    GeographyExposureBreakdown, HoldingMetric, PeriodChange, PortfolioAnalytics, TrackAnalytics,
};
pub use classifier::classify_holding;
pub use config::{
    AppConfig, ClaudeConfig, ConfigError, OpenAiConfig, StorageConfig, TossConfig,
};
pub use domain::{
    is_allowed_subagent_model, ActionKind, ActionPriority, ActionStatus, AgentPreset,
    AgentProfile, AgentRole, AgentRoutingPolicy, AssetClass, AssetClassificationOverride,
    CashBalance, ClaudeModelInfo, Currency, EffortLevel, FxExposure, Holding, IpsPolicy,
    LlmProvider, MarketColorMode, PortfolioSnapshot, StrategyAction, StrategyHorizon,
    StrategyReport, ThemePreference, Track, UiDensity, UiPreferences,
};
pub use progress::{
    FnProgressHook, NoopProgressHook, PipelineKind, PipelineStage, ProcessTracker, ProgressHook,
    ProgressSnapshot, StageStatus,
};
pub use technicals::{compute_technicals, OhlcBar, TechnicalSummary};
