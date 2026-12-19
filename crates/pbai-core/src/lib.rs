//! Core domain types, `.env` configuration, 2-Track asset classification,
//! and deterministic portfolio quantitative, rebalancing, and backtest engines for PBai.

pub mod analytics;
pub mod backtest;
pub mod classifier;
pub mod config;
pub mod domain;
pub mod progress;
pub mod quant;
pub mod rebalance;
pub mod technicals;

pub use analytics::{
    compute_analytics, AssetClassMetric, ContributionGuidance, CurrencyExposureBreakdown,
    DataQuality, GeographyExposureBreakdown, HoldingMetric, PeriodChange, PortfolioAnalytics,
    TrackAnalytics,
};
pub use backtest::{
    run_backtest, BacktestConfig, BacktestResult, EquityPoint, RebalanceSchedule,
};
pub use classifier::classify_holding;
pub use config::{
    AppConfig, ClaudeConfig, ConfigError, OpenAiConfig, StorageConfig, TossConfig,
};
pub use domain::{
    infer_provider_for_model, is_allowed_subagent_model, ActionKind, ActionPriority,
    ActionStatus, AgentPreset, AgentProfile, AgentRole, AgentRoutingPolicy, AssetClass,
    AssetClassificationOverride, CashBalance, CashStatus, ChatMessage, ClaudeModelInfo, Currency,
    DataSource, EffortLevel, FxExposure, FxRate, FxSource, Holding, InlineActionProposal, InvestmentMemory, IpsPolicy,
    LlmProvider, MarketColorMode, MemoryCategory, PortfolioSnapshot, SidePanelMode,
    SidePanelScope, StrategyAction, StrategyHorizon, StrategyReport, ThemePreference, Track,
    UiDensity, UiPreferences, WatchlistItem, CASH_CURRENCIES,
};
pub use progress::{
    AgentTaskRun, FnProgressHook, NoopProgressHook, PipelineKind, PipelineStage, ProcessTracker,
    ProgressHook, ProgressSnapshot, StageStatus,
};
pub use quant::{
    compute_portfolio_quant, AssetRiskMetric, CorrelationMatrix, PortfolioQuantReport,
};
pub use rebalance::{
    simulate_rebalance, RebalanceMode, RebalanceOrderSuggestion, RebalancePlan, RebalanceRequest,
    RebalanceSide, RebalanceWithheld,
};
pub use technicals::{compute_technicals, OhlcBar, TechnicalSummary};
