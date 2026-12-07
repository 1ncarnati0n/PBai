//! Core domain types, `.env` configuration, 2-Track asset classification,
//! and deterministic portfolio quantitative analytics for PBai.

pub mod analytics;
pub mod classifier;
pub mod config;
pub mod domain;

pub use analytics::{
    compute_analytics, AssetClassMetric, ContributionGuidance, CurrencyExposureBreakdown,
    GeographyExposureBreakdown, HoldingMetric, PeriodChange, PortfolioAnalytics, TrackAnalytics,
};
pub use classifier::classify_holding;
pub use config::{AppConfig, ClaudeConfig, ConfigError, StorageConfig, TossConfig};
pub use domain::{
    ActionKind, ActionPriority, ActionStatus, AssetClass, AssetClassificationOverride,
    CashBalance, Currency, FxExposure, Holding, IpsPolicy, PortfolioSnapshot, StrategyAction,
    StrategyHorizon, StrategyReport, Track,
};
