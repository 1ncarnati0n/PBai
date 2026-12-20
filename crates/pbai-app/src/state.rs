use std::collections::{BTreeMap, HashMap, HashSet};
use std::sync::Arc;
use std::time::Duration;

use chrono::{DateTime, Utc};
use ely_gpui_component::finance::{Arrangement, ChartKind, ChartSync};
use ely_gpui_component::forms::{InputEvent, TextInput};
use ely_gpui_component::theme::{ActiveTheme, Density, Mode, Theme};
use gpui::{App, AppContext, Context, Entity, FocusHandle, Subscription, Window};
use pbai_claude::{
    build_advisor_system_prompt, run_subagent_preanalysis, AnalysisContext, ClaudeClient,
    OpenAiSubagentClient,
};
use pbai_core::{
    compute_analytics, compute_portfolio_quant, compute_technicals, run_backtest,
    simulate_rebalance, ActionStatus, AgentPreset, AgentRole, AgentRoutingPolicy, AgentTaskRun,
    AppConfig, AssetClass, AssetClassificationOverride, BacktestConfig, BacktestResult,
    ClaudeModelInfo, Currency, EffortLevel, FxExposure, InvestmentMemory, IpsPolicy,
    MarketColorMode, MemoryCategory, OhlcBar, PipelineKind, PortfolioAnalytics,
    PortfolioQuantReport, PortfolioSnapshot, ProcessTracker, ProgressHook, ProgressSnapshot,
    RebalanceMode, RebalancePlan, RebalanceRequest, RebalanceSchedule, SidePanelScope,
    StrategyAction, StrategyHorizon, StrategyReport, ThemePreference, Track, UiDensity,
    UiPreferences, WatchlistItem,
};
use pbai_storage::{ReportSummary, Storage};
use pbai_toss::{CandleDto, LiveTossClient, MockTossClient, TossDataProvider};
use rust_decimal::{dec, Decimal};
use secrecy::SecretString;
use tracing::warn;
use uuid::Uuid;

use crate::agent_ux::{
    extract_inline_mentions, parse_inline_action_proposals, parse_slash_command,
    strip_trailing_mention_token, ChatMessage, ContextChip, ParsedSlashCommand, SidePanelMode,
};
use crate::chart::convert_to_ely_candles;
use crate::format::{fmt_krw, fmt_signed_pct, fmt_usd};
use crate::runtime::TokioBridge;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum ActivePage {
    Dashboard,
    Charts,
    Portfolio,
    QuantLab,
    Strategy,
    Memory,
    Settings,
}

impl ActivePage {
    pub fn label_ko(&self) -> &'static str {
        match self {
            ActivePage::Dashboard => "개요",
            ActivePage::Portfolio => "보유 종목",
            ActivePage::QuantLab => "퀀트 랩",
            ActivePage::Charts => "차트",
            ActivePage::Strategy => "투자 전략",
            ActivePage::Memory => "투자 메모리",
            ActivePage::Settings => "설정",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum ThreadKey {
    Shared,
    Page(ActivePage),
}

impl ThreadKey {
    pub fn storage_key(&self) -> String {
        match self {
            ThreadKey::Shared => "shared".to_string(),
            ThreadKey::Page(ActivePage::Dashboard) => "page:dashboard".to_string(),
            ThreadKey::Page(ActivePage::Charts) => "page:charts".to_string(),
            ThreadKey::Page(ActivePage::Portfolio) => "page:portfolio".to_string(),
            ThreadKey::Page(ActivePage::QuantLab) => "page:quant_lab".to_string(),
            ThreadKey::Page(ActivePage::Strategy) => "page:strategy".to_string(),
            ThreadKey::Page(ActivePage::Memory) => "page:memory".to_string(),
            ThreadKey::Page(ActivePage::Settings) => "page:settings".to_string(),
        }
    }

    pub fn from_storage_key(raw: &str) -> Option<Self> {
        match raw {
            "shared" => Some(ThreadKey::Shared),
            "page:dashboard" => Some(ThreadKey::Page(ActivePage::Dashboard)),
            "page:charts" => Some(ThreadKey::Page(ActivePage::Charts)),
            "page:portfolio" => Some(ThreadKey::Page(ActivePage::Portfolio)),
            "page:quant_lab" => Some(ThreadKey::Page(ActivePage::QuantLab)),
            "page:strategy" => Some(ThreadKey::Page(ActivePage::Strategy)),
            "page:memory" => Some(ThreadKey::Page(ActivePage::Memory)),
            "page:settings" => Some(ThreadKey::Page(ActivePage::Settings)),
            _ => None,
        }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum MemoryViewMode {
    #[default]
    Preview,
    Edit,
}

impl MemoryViewMode {
    pub fn as_str(&self) -> &'static str {
        match self {
            MemoryViewMode::Preview => "preview",
            MemoryViewMode::Edit => "edit",
        }
    }

    pub fn from_str_lossy(raw: &str) -> Self {
        match raw {
            "edit" => MemoryViewMode::Edit,
            _ => MemoryViewMode::Preview,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ChartRange {
    M1,
    M3,
    M6,
    All,
}

impl ChartRange {
    pub fn as_str(&self) -> &'static str {
        match self {
            ChartRange::M1 => "1M",
            ChartRange::M3 => "3M",
            ChartRange::M6 => "6M",
            ChartRange::All => "ALL",
        }
    }

    pub fn from_str_lossy(raw: &str) -> Self {
        match raw {
            "1M" => ChartRange::M1,
            "6M" => ChartRange::M6,
            "ALL" => ChartRange::All,
            _ => ChartRange::M3,
        }
    }

    pub fn bars_limit(&self) -> Option<usize> {
        match self {
            ChartRange::M1 => Some(22),
            ChartRange::M3 => Some(65),
            ChartRange::M6 => Some(130),
            ChartRange::All => None,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum InspectorTab {
    Technicals,
    Classification,
}

impl InspectorTab {
    pub fn as_str(&self) -> &'static str {
        match self {
            InspectorTab::Technicals => "technicals",
            InspectorTab::Classification => "classification",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DashboardMapMode {
    Heatmap,
    Treemap,
}

impl DashboardMapMode {
    pub fn as_str(&self) -> &'static str {
        match self {
            DashboardMapMode::Heatmap => "heatmap",
            DashboardMapMode::Treemap => "treemap",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DashboardTab {
    Overview,
    Allocation,
    Performance,
}

impl DashboardTab {
    pub fn as_str(&self) -> &'static str {
        match self {
            DashboardTab::Overview => "overview",
            DashboardTab::Allocation => "allocation",
            DashboardTab::Performance => "performance",
        }
    }

    pub fn from_str_lossy(raw: &str) -> Self {
        match raw {
            "allocation" => DashboardTab::Allocation,
            "performance" => DashboardTab::Performance,
            _ => DashboardTab::Overview,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum QuantLabTab {
    RiskMatrix,
    Rebalance,
    Backtest,
    Watchlist,
}

impl QuantLabTab {
    pub fn as_str(&self) -> &'static str {
        match self {
            QuantLabTab::RiskMatrix => "risk",
            QuantLabTab::Rebalance => "rebalance",
            QuantLabTab::Backtest => "backtest",
            QuantLabTab::Watchlist => "watchlist",
        }
    }

    pub fn from_str_lossy(raw: &str) -> Self {
        match raw {
            "rebalance" => QuantLabTab::Rebalance,
            "backtest" => QuantLabTab::Backtest,
            "watchlist" => QuantLabTab::Watchlist,
            _ => QuantLabTab::RiskMatrix,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ToastNotice {
    pub id: u64,
    pub is_error: bool,
    pub message: String,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SettingsTab {
    Appearance,
    ApiKeys,
    IpsPolicy,
    Agents,
}

impl SettingsTab {
    pub fn as_str(&self) -> &'static str {
        match self {
            SettingsTab::Appearance => "appearance",
            SettingsTab::ApiKeys => "api",
            SettingsTab::IpsPolicy => "ips",
            SettingsTab::Agents => "agents",
        }
    }

    pub fn from_str_lossy(raw: &str) -> Self {
        match raw {
            "api" => SettingsTab::ApiKeys,
            "ips" => SettingsTab::IpsPolicy,
            "agents" => SettingsTab::Agents,
            _ => SettingsTab::Appearance,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[allow(dead_code)]
pub enum PortfolioSortKey {
    Evaluation,
    ProfitLossRate,
    ProfitLossKrw,
    Weight,
    Symbol,
    Name,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FxFilter {
    All,
    KrwPure,
    KrwHedged,
    KrwUnhedged,
    UsdDirect,
}

impl FxFilter {
    pub fn as_str(&self) -> &'static str {
        match self {
            FxFilter::All => "all",
            FxFilter::KrwPure => "krw_pure",
            FxFilter::KrwHedged => "krw_h",
            FxFilter::KrwUnhedged => "krw_uh",
            FxFilter::UsdDirect => "usd",
        }
    }

    pub fn from_str_lossy(raw: &str) -> Self {
        match raw {
            "krw_pure" => FxFilter::KrwPure,
            "krw_h" => FxFilter::KrwHedged,
            "krw_uh" => FxFilter::KrwUnhedged,
            "usd" => FxFilter::UsdDirect,
            _ => FxFilter::All,
        }
    }

    pub fn matches(&self, fx: FxExposure) -> bool {
        match self {
            FxFilter::All => true,
            FxFilter::KrwPure => fx == FxExposure::KrwPure,
            FxFilter::KrwHedged => fx == FxExposure::KrwHedgedGlobal,
            FxFilter::KrwUnhedged => fx == FxExposure::KrwUnhedgedGlobal,
            FxFilter::UsdDirect => fx == FxExposure::UsdDirect,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TrackFilter {
    All,
    TrackA,
    TrackB,
}

/// The app reads and stores snapshots by the same LIVE/MOCK value the core records on them.
pub use pbai_core::DataSource;

/// Rows read to collect the 60 most recent snapshots of one source out of a mixed table.
const SNAPSHOT_HISTORY_SCAN: usize = 240;

struct ChannelProgressHook(async_channel::Sender<ProgressSnapshot>);

impl ProgressHook for ChannelProgressHook {
    fn on_progress(&self, snapshot: ProgressSnapshot) {
        let _ = self.0.try_send(snapshot);
    }
}

pub struct PbaiApp {
    pub focus_handle: FocusHandle,
    pub bridge: TokioBridge,
    pub config: AppConfig,
    pub ips: IpsPolicy,
    pub agent_policy: AgentRoutingPolicy,
    pub available_models: Vec<ClaudeModelInfo>,
    pub available_gpt_models: Vec<ClaudeModelInfo>,
    pub is_loading_models: bool,
    pub is_loading_gpt_models: bool,
    pub overrides: Vec<AssetClassificationOverride>,
    pub latest_snapshot: Option<PortfolioSnapshot>,
    pub snapshot_history: Vec<PortfolioSnapshot>,
    pub analytics: Option<PortfolioAnalytics>,
    pub quant_report: Option<PortfolioQuantReport>,
    pub rebalance_plan: Option<RebalancePlan>,
    /// Why the last simulation produced no plan (a cash balance was missing).
    pub rebalance_withheld: Option<String>,
    pub latest_backtest: Option<BacktestResult>,
    pub watchlist: Vec<WatchlistItem>,
    pub quant_lab_tab: QuantLabTab,
    pub rebalance_new_cash_krw: Decimal,
    pub rebalance_mode: RebalanceMode,
    pub rebalance_use_excess_cash: bool,
    pub rebalance_history: Vec<(Uuid, DateTime<Utc>, RebalancePlan)>,
    pub backtest_schedule: RebalanceSchedule,
    pub backtest_monthly_dca_krw: Decimal,
    pub backtest_history: Vec<(Uuid, DateTime<Utc>, BacktestResult)>,
    pub is_fetching_all_candles: bool,
    pub watchlist_add_symbol_input: Entity<TextInput>,
    pub watchlist_add_name_input: Entity<TextInput>,
    pub watchlist_add_track: Track,
    pub reports_by_horizon: HashMap<StrategyHorizon, StrategyReport>,
    pub report_history: Vec<ReportSummary>,
    pub actions: Vec<StrategyAction>,
    pub active_page: ActivePage,
    pub track_filter: TrackFilter,
    pub data_source: DataSource,
    pub dashboard_map_mode: DashboardMapMode,
    pub dashboard_tab: DashboardTab,
    pub settings_tab: SettingsTab,
    pub inspector_collapsed: bool,
    pub command_palette_open: bool,
    pub recent_commands: Vec<String>,
    pub drawer_symbol: Option<String>,
    pub portfolio_sort_key: PortfolioSortKey,
    pub portfolio_sort_desc: bool,
    pub portfolio_fx_filter: FxFilter,
    pub selected_horizon: StrategyHorizon,
    pub selected_symbol: Option<String>,
    pub candles_cache: HashMap<String, Vec<CandleDto>>,
    pub loading_symbols: HashSet<String>,
    pub is_loading_candles: bool,
    pub chart_kind: ChartKind,
    pub chart_range: ChartRange,
    pub chart_arrangement: Arrangement,
    pub chart_slots: [Option<String>; 4],
    pub active_chart_slot: usize,
    pub chart_sync: Entity<ChartSync>,
    pub chart_show_ma: bool,
    pub chart_show_bb: bool,
    pub chart_show_volume: bool,
    pub chart_show_rsi: bool,
    pub chart_show_macd: bool,
    pub inspector_tab: InspectorTab,
    pub streaming_text: String,
    pub is_analyzing: bool,
    pub is_fetching: bool,
    pub active_progress: Option<ProgressSnapshot>,
    pub agent_tasks: Vec<AgentTaskRun>,
    pub activity_open: bool,
    pub selected_activity_task_id: Option<Uuid>,
    pub activity_filter: Option<PipelineKind>,
    pub toasts: Vec<ToastNotice>,
    next_toast_id: u64,
    pub advisor_threads: HashMap<ThreadKey, Vec<ChatMessage>>,
    pub advisor_drafts: HashMap<ThreadKey, String>,
    pub active_chat_thread: Option<ThreadKey>,
    pub side_panel_expanded: bool,
    pub side_panel_mode: SidePanelMode,
    pub pinned_context_chips: Vec<ContextChip>,
    pub mute_active_view_chip: bool,
    pub context_picker_open: bool,
    pub advisor_streaming: String,
    pub is_chatting: bool,
    pub claude_key_input: Entity<TextInput>,
    pub openai_key_input: Entity<TextInput>,
    pub advisor_input: Entity<TextInput>,
    pub watchlist_filter_input: Entity<TextInput>,
    pub portfolio_filter_input: Entity<TextInput>,
    pub memories: Vec<InvestmentMemory>,
    pub selected_memory_id: Option<Uuid>,
    pub memory_view_mode: MemoryViewMode,
    pub memory_append_input: Entity<TextInput>,
    pub memory_new_title_input: Entity<TextInput>,
    pub memory_new_symbol_input: Entity<TextInput>,
    pub memory_new_category: MemoryCategory,
    pub ui_prefs: UiPreferences,
    _subscriptions: Vec<Subscription>,
}

impl PbaiApp {
    pub fn new(window: &mut Window, cx: &mut Context<Self>) -> Self {
        let focus_handle = cx.focus_handle();
        let bridge = TokioBridge::new().expect("tokio runtime");
        let config = AppConfig::from_env().unwrap_or_else(|e| {
            warn!("환경설정 로드 오류({e}), 기본값으로 시작합니다");
            AppConfig {
                env_file_loaded: false,
                toss: pbai_core::TossConfig {
                    client_id: None,
                    client_secret: None,
                    account_seq: None,
                    base_url: "https://openapi.tossinvest.com".to_string(),
                    default_usd_krw_rate: Decimal::from(1400),
                },
                claude: pbai_core::ClaudeConfig {
                    api_key: None,
                    model_daily: "claude-sonnet-5-5".to_string(),
                    model_strategic: "claude-opus-5-5".to_string(),
                    model_quarterly: None,
                    model_monthly: None,
                    model_weekly: None,
                    model_advisor: None,
                    model_classifier: None,
                    base_url: "https://api.anthropic.com".to_string(),
                },
                openai: pbai_core::OpenAiConfig {
                    api_key: None,
                    base_url: "https://api.openai.com/v1".to_string(),
                    subagent_model: "gpt-6.1-terra".to_string(),
                    subagent_model_override: None,
                },
                storage: pbai_core::StorageConfig {
                    db_path: std::path::PathBuf::from("data/pbai.db"),
                },
            }
        });

        // PBAI_MOCK=1: design loop never shows the real account.
        let data_source = if config.toss.is_configured() && std::env::var_os("PBAI_MOCK").is_none() {
            DataSource::Live
        } else {
            DataSource::Mock
        };

        let claude_key_input = cx.new(|cx| {
            TextInput::new(window, cx)
                .placeholder("sk-ant-... (오늘 사용할 Claude API 키 입력)")
                .masked()
        });
        let openai_key_input = cx.new(|cx| {
            TextInput::new(window, cx)
                .placeholder("sk-... (선택: OpenAI GPT 서브에이전트용 API 키 입력)")
                .masked()
        });
        let advisor_input = cx.new(|cx| {
            TextInput::new(window, cx)
                .placeholder("현재 화면·포트폴리오에 대해 질문하세요 (Enter 전송)")
        });
        let watchlist_filter_input = cx.new(|cx| {
            TextInput::new(window, cx).placeholder("종목 코드/이름 필터...")
        });
        let portfolio_filter_input = cx.new(|cx| {
            TextInput::new(window, cx).placeholder("종목 코드/이름 검색...")
        });
        let watchlist_add_symbol_input = cx.new(|cx| {
            TextInput::new(window, cx).placeholder("티커 입력 (예: 005930, NVDA, QQQM)")
        });
        let watchlist_add_name_input = cx.new(|cx| {
            TextInput::new(window, cx).placeholder("종목명 입력 (예: 삼성전자, NVIDIA)")
        });
        let memory_append_input = cx.new(|cx| {
            TextInput::new(window, cx).placeholder("새 투자 원칙/메모 항목 추가 (Enter로 저장)")
        });
        let memory_new_title_input = cx.new(|cx| {
            TextInput::new(window, cx).placeholder("메모 제목 (예: NVDA 장기 논리)")
        });
        let memory_new_symbol_input = cx.new(|cx| {
            TextInput::new(window, cx).placeholder("종목 티커 (선택: NVDA, 360750)")
        });
        let chart_sync = cx.new(|_| ChartSync::default());

        let sub = cx.subscribe(&advisor_input, |this, input, event: &InputEvent, cx| {
            match event {
                InputEvent::Changed => {
                    let key = this.current_thread_key();
                    let text = input.read(cx).text().to_string();
                    if text.is_empty() {
                        this.advisor_drafts.remove(&key);
                    } else {
                        this.advisor_drafts.insert(key, text);
                    }
                    cx.notify();
                }
                InputEvent::Submit => {
                    let text = input.read(cx).text().trim().to_string();
                    if !text.is_empty() && !this.is_chatting {
                        let key = this.current_thread_key();
                        this.advisor_drafts.remove(&key);
                        input.update(cx, |state, cx| state.set_text("", cx));
                        this.submit_advisor_input(text, cx);
                    }
                }
                _ => {}
            }
        });
        let filter_sub = cx.subscribe(&watchlist_filter_input, |_this, _input, event: &InputEvent, cx| {
            if matches!(event, InputEvent::Changed) {
                cx.notify();
            }
        });
        let port_filter_sub = cx.subscribe(&portfolio_filter_input, |_this, _input, event: &InputEvent, cx| {
            if matches!(event, InputEvent::Changed) {
                cx.notify();
            }
        });
        let appearance_sub = cx.observe_window_appearance(window, |this, window, cx| {
            if this.ui_prefs.theme == ThemePreference::System {
                Theme::set_mode(window.appearance().into(), cx);
                cx.notify();
            }
        });
        let mem_append_sub = cx.subscribe(&memory_append_input, |this, input, event: &InputEvent, cx| {
            if *event == InputEvent::Submit {
                let text = input.read(cx).text().trim().to_string();
                if !text.is_empty() {
                    input.update(cx, |s, cx| s.set_text("", cx));
                    this.append_line_to_selected_memory(text, cx);
                }
            }
        });

        let mut app = Self {
            focus_handle,
            bridge,
            config,
            ips: IpsPolicy::default(),
            agent_policy: AgentRoutingPolicy::default(),
            available_models: AgentRoutingPolicy::curated_default_models(),
            available_gpt_models: AgentRoutingPolicy::curated_default_gpt_models(),
            is_loading_models: false,
            is_loading_gpt_models: false,
            overrides: Vec::new(),
            latest_snapshot: None,
            snapshot_history: Vec::new(),
            analytics: None,
            quant_report: None,
            rebalance_plan: None,
            rebalance_withheld: None,
            latest_backtest: None,
            watchlist: Vec::new(),
            quant_lab_tab: QuantLabTab::RiskMatrix,
            rebalance_new_cash_krw: dec!(1_000_000),
            rebalance_mode: RebalanceMode::CashOnly,
            rebalance_use_excess_cash: false,
            rebalance_history: Vec::new(),
            backtest_schedule: RebalanceSchedule::Quarterly,
            backtest_monthly_dca_krw: dec!(1_000_000),
            backtest_history: Vec::new(),
            is_fetching_all_candles: false,
            watchlist_add_symbol_input,
            watchlist_add_name_input,
            watchlist_add_track: Track::UsdDirectTrack,
            reports_by_horizon: HashMap::new(),
            report_history: Vec::new(),
            actions: Vec::new(),
            // PBAI_PAGE=charts etc: open straight on the screen being designed.
            active_page: match std::env::var("PBAI_PAGE").as_deref() {
                Ok("charts") => ActivePage::Charts,
                Ok("portfolio") => ActivePage::Portfolio,
                Ok("quant") => ActivePage::QuantLab,
                Ok("strategy") => ActivePage::Strategy,
                Ok("memory") => ActivePage::Memory,
                Ok("settings") => ActivePage::Settings,
                _ => ActivePage::Dashboard,
            },
            track_filter: TrackFilter::All,
            data_source,
            dashboard_map_mode: DashboardMapMode::Heatmap,
            dashboard_tab: DashboardTab::Overview,
            settings_tab: SettingsTab::Appearance,
            inspector_collapsed: false,
            command_palette_open: false,
            recent_commands: Vec::new(),
            drawer_symbol: None,
            portfolio_sort_key: PortfolioSortKey::Evaluation,
            portfolio_sort_desc: true,
            portfolio_fx_filter: FxFilter::All,
            selected_horizon: StrategyHorizon::Daily,
            selected_symbol: None,
            candles_cache: HashMap::new(),
            loading_symbols: HashSet::new(),
            is_loading_candles: false,
            chart_kind: ChartKind::Candles,
            chart_range: ChartRange::M3,
            chart_arrangement: Arrangement::One,
            chart_slots: [None, None, None, None],
            active_chart_slot: 0,
            chart_sync,
            chart_show_ma: true,
            chart_show_bb: false,
            chart_show_volume: true,
            chart_show_rsi: true,
            chart_show_macd: false,
            inspector_tab: InspectorTab::Technicals,
            streaming_text: String::new(),
            is_analyzing: false,
            is_fetching: false,
            active_progress: None,
            agent_tasks: Vec::new(),
            activity_open: false,
            selected_activity_task_id: None,
            activity_filter: None,
            toasts: Vec::new(),
            next_toast_id: 1,
            advisor_threads: HashMap::new(),
            advisor_drafts: HashMap::new(),
            active_chat_thread: None,
            side_panel_expanded: false,
            side_panel_mode: SidePanelMode::Chat,
            pinned_context_chips: Vec::new(),
            mute_active_view_chip: false,
            context_picker_open: false,
            advisor_streaming: String::new(),
            is_chatting: false,
            claude_key_input,
            openai_key_input,
            advisor_input,
            watchlist_filter_input,
            portfolio_filter_input,
            memories: Vec::new(),
            selected_memory_id: None,
            memory_view_mode: MemoryViewMode::Preview,
            memory_append_input,
            memory_new_title_input,
            memory_new_symbol_input,
            memory_new_category: MemoryCategory::Custom,
            ui_prefs: UiPreferences::default(),
            _subscriptions: vec![
                sub,
                filter_sub,
                port_filter_sub,
                appearance_sub,
                mem_append_sub,
            ],
        };

        app.load_from_storage();
        app.apply_ui_preferences_now(window, cx);
        app.seed_chart_slots_from_analytics();

        if app.latest_snapshot.is_none() && app.data_source == DataSource::Mock {
            app.refresh_portfolio(cx);
        }
        if app.config.claude.is_configured() {
            app.fetch_claude_models(cx);
        }
        if app.config.openai.is_configured() {
            app.fetch_gpt_models(cx);
        }

        app
    }

    /// Loads the latest snapshot, its analytics and the history of the current LIVE/MOCK source
    /// only, so a MOCK row never fills the LIVE screen (or the other way round).
    fn reload_snapshots(&mut self, store: &Storage) {
        let source = self.data_source;
        self.latest_snapshot = None;
        self.analytics = None;
        if let Ok(Some(snap)) = store.latest_snapshot(source) {
            let prior = store.snapshot_before(source, snap.captured_at).ok().flatten();
            self.analytics = Some(compute_analytics(&snap, &self.ips, prior.as_ref()));
            self.latest_snapshot = Some(snap);
        }
        self.snapshot_history = store
            .list_snapshots(SNAPSHOT_HISTORY_SCAN)
            .map(|snaps| {
                snaps
                    .into_iter()
                    .filter(|s| s.source == Some(source))
                    .take(60)
                    .collect()
            })
            .unwrap_or_default();
    }

    /// Re-reads the snapshots of the current source after LIVE/MOCK changes.
    fn reload_snapshots_for_source(&mut self) {
        if let Ok(store) = Storage::open(&self.config.storage.db_path) {
            self.reload_snapshots(&store);
        } else {
            self.latest_snapshot = None;
            self.analytics = None;
            self.snapshot_history.clear();
        }
        self.recompute_core_engines();
    }

    pub fn load_from_storage(&mut self) {
        match Storage::open(&self.config.storage.db_path) {
            Ok(store) => {
                if let Ok(ips) = store.get_ips_policy() {
                    self.rebalance_new_cash_krw = ips.monthly_contribution_krw;
                    self.backtest_monthly_dca_krw = ips.monthly_contribution_krw;
                    self.ips = ips;
                }
                if let Ok(mut policy) = store.get_agent_routing_policy() {
                    self.config.apply_agent_env_overrides(&mut policy);
                    self.agent_policy = policy;
                }
                if let Ok(ui_prefs) = store.get_ui_preferences() {
                    self.ui_prefs = ui_prefs;
                }
                if let Ok(ov) = store.list_asset_overrides() {
                    self.overrides = ov;
                }
                self.reload_snapshots(&store);
                self.reports_by_horizon.clear();
                for h in [
                    StrategyHorizon::Daily,
                    StrategyHorizon::Weekly,
                    StrategyHorizon::Monthly,
                    StrategyHorizon::Quarterly,
                ] {
                    if let Ok(Some(rep)) = store.latest_report_for_horizon(h) {
                        self.reports_by_horizon.insert(h, rep);
                    }
                }
                if let Ok(hist) = store.list_reports(None, 20) {
                    self.report_history = hist;
                }
                if let Ok(acts) = store.list_actions(None, 40) {
                    self.actions = acts;
                }
                if let Ok(wl) = store.list_watchlist_items() {
                    self.watchlist = wl;
                }
                if let Ok(plans) = store.list_rebalance_plans(10) {
                    self.rebalance_history = plans;
                }
                if let Ok(runs) = store.list_backtest_runs(10) {
                    self.latest_backtest = runs.first().map(|(_, _, r)| r.clone());
                    self.backtest_history = runs;
                }
                if let Ok(tasks) = store.list_agent_task_runs(40) {
                    if self.selected_activity_task_id.is_none() {
                        self.selected_activity_task_id = tasks.first().map(|t| t.id);
                    }
                    self.agent_tasks = tasks;
                }
                let _ = store.seed_default_memories_if_empty();
                if let Ok(mems) = store.list_investment_memories() {
                    if self
                        .selected_memory_id
                        .is_none_or(|id| !mems.iter().any(|m| m.id == id))
                    {
                        self.selected_memory_id = mems.first().map(|m| m.id);
                    }
                    self.memories = mems;
                    self.sync_memories_to_disk();
                }
                if !self.is_chatting {
                    if let Ok(rows) = store.load_all_advisor_threads() {
                        self.advisor_threads.clear();
                        for (k_str, msgs) in rows {
                            if let Some(k) = ThreadKey::from_storage_key(&k_str) {
                                self.advisor_threads.insert(k, msgs);
                            }
                        }
                    }
                }
                self.recompute_core_engines();
            }
            Err(e) => {
                let id = self.next_toast_id;
                self.next_toast_id += 1;
                self.toasts.push(ToastNotice {
                    id,
                    is_error: true,
                    message: format!("SQLite 로드 실패: {e}"),
                });
            }
        }
    }

    pub fn set_status(&mut self, is_error: bool, msg: impl Into<String>, cx: &mut Context<Self>) {
        let message = msg.into();
        self.toasts.retain(|t| t.message != message);
        let id = self.next_toast_id;
        self.next_toast_id += 1;
        self.toasts.push(ToastNotice {
            id,
            is_error,
            message,
        });
        while self.toasts.len() > 2 {
            self.toasts.remove(0);
        }
        let ttl = Duration::from_millis(if is_error { 6000 } else { 2500 });
        cx.spawn(async move |this, cx| {
            cx.background_executor().timer(ttl).await;
            let _ = this.update(cx, |app, cx| app.dismiss_toast(id, cx));
        })
        .detach();
        cx.notify();
    }

    pub fn dismiss_toast(&mut self, id: u64, cx: &mut Context<Self>) {
        let prev_len = self.toasts.len();
        self.toasts.retain(|t| t.id != id);
        if self.toasts.len() != prev_len {
            cx.notify();
        }
    }

    pub fn set_progress(&mut self, snap: ProgressSnapshot, cx: &mut Context<Self>) {
        let finished_ok = snap.is_finished && !snap.is_error;
        let marker = snap.started_at;
        let pid = snap.pipeline_id;

        if let Some(existing) = self.agent_tasks.iter_mut().find(|t| t.id == pid) {
            existing.apply_snapshot(&snap);
        } else {
            self.agent_tasks.insert(0, AgentTaskRun::from_snapshot(&snap));
            if self.agent_tasks.len() > 40 {
                self.agent_tasks.truncate(40);
            }
        }
        if self.selected_activity_task_id.is_none() {
            self.selected_activity_task_id = Some(pid);
        }
        if snap.is_finished {
            self.persist_agent_task_by_id(pid);
        }

        self.active_progress = Some(snap);
        cx.notify();
        if finished_ok {
            cx.spawn(async move |this, cx| {
                cx.background_executor()
                    .timer(Duration::from_millis(2500))
                    .await;
                let _ = this.update(cx, |app, cx| {
                    if let Some(cur) = &app.active_progress {
                        if cur.is_finished && !cur.is_error && cur.started_at == marker {
                            app.active_progress = None;
                            cx.notify();
                        }
                    }
                });
            })
            .detach();
        }
    }

    fn persist_agent_task_by_id(&self, id: Uuid) {
        if let Some(task) = self.agent_tasks.iter().find(|t| t.id == id) {
            if let Ok(store) = Storage::open(&self.config.storage.db_path) {
                let _ = store.upsert_agent_task_run(task);
            }
        }
    }

    pub fn toggle_activity_view(&mut self, cx: &mut Context<Self>) {
        self.activity_open = !self.activity_open;
        if self.activity_open && self.selected_activity_task_id.is_none() {
            self.selected_activity_task_id = self.agent_tasks.first().map(|t| t.id);
        }
        cx.notify();
    }

    pub fn open_activity_task(&mut self, task_id: Uuid, cx: &mut Context<Self>) {
        self.selected_activity_task_id = Some(task_id);
        self.activity_open = true;
        cx.notify();
    }

    pub fn close_activity_view(&mut self, cx: &mut Context<Self>) {
        self.activity_open = false;
        cx.notify();
    }

    pub fn select_activity_task(&mut self, task_id: Uuid, cx: &mut Context<Self>) {
        self.selected_activity_task_id = Some(task_id);
        cx.notify();
    }

    pub fn set_activity_filter(&mut self, filter: Option<PipelineKind>, cx: &mut Context<Self>) {
        self.activity_filter = filter;
        cx.notify();
    }

    pub fn clear_finished_activity_tasks(&mut self, cx: &mut Context<Self>) {
        self.agent_tasks.retain(|t| !t.is_finished);
        if let Some(sel) = self.selected_activity_task_id {
            if !self.agent_tasks.iter().any(|t| t.id == sel) {
                self.selected_activity_task_id = self.agent_tasks.first().map(|t| t.id);
            }
        }
        if let Ok(store) = Storage::open(&self.config.storage.db_path) {
            let _ = store.clear_finished_agent_task_runs();
        }
        cx.notify();
    }

    pub fn active_running_tasks_count(&self) -> usize {
        self.agent_tasks.iter().filter(|t| !t.is_finished).count()
    }

    pub fn resolve_mode(&self, window: &Window) -> Mode {
        match self.ui_prefs.theme {
            ThemePreference::Light => Mode::Light,
            ThemePreference::Dark => Mode::Dark,
            ThemePreference::System => window.appearance().into(),
        }
    }

    fn to_ely_density(density: UiDensity) -> Density {
        match density {
            UiDensity::Compact => Density::Compact,
            UiDensity::Standard => Density::Standard,
            UiDensity::Comfortable => Density::Comfortable,
        }
    }

    pub fn apply_ui_preferences_now(&self, window: &Window, cx: &mut Context<Self>) {
        let mode = self.resolve_mode(window);
        let density = Self::to_ely_density(self.ui_prefs.density);
        crate::theme::install_pbai_theme(
            mode,
            density,
            self.ui_prefs.high_contrast,
            self.ui_prefs.color_blind_safe,
            true,
            cx,
        );
    }

    pub fn save_ui_preferences(&self) {
        if let Ok(store) = Storage::open(&self.config.storage.db_path) {
            let _ = store.save_ui_preferences(&self.ui_prefs);
        }
    }

    pub fn set_theme_preference(
        &mut self,
        pref: ThemePreference,
        window: &Window,
        cx: &mut Context<Self>,
    ) {
        self.ui_prefs.theme = pref;
        let mode = self.resolve_mode(window);
        crate::theme::install_pbai_theme(
            mode,
            Self::to_ely_density(self.ui_prefs.density),
            self.ui_prefs.high_contrast,
            self.ui_prefs.color_blind_safe,
            false,
            cx,
        );
        self.save_ui_preferences();
        self.set_status(
            false,
            format!("테마 모드 → {} (자동 저장됨)", pref.label_ko()),
            cx,
        );
    }

    pub fn cycle_theme_preference(&mut self, window: &Window, cx: &mut Context<Self>) {
        let next = self.ui_prefs.theme.next();
        self.set_theme_preference(next, window, cx);
    }

    pub fn set_market_color_mode(&mut self, mode: MarketColorMode, cx: &mut Context<Self>) {
        self.ui_prefs.market_color = mode;
        self.save_ui_preferences();
        self.set_status(
            false,
            format!("시세·손익 컬러 → {} (자동 저장됨)", mode.label_ko()),
            cx,
        );
    }

    #[allow(dead_code)]
    pub fn toggle_portfolio_sort(&mut self, key: PortfolioSortKey, cx: &mut Context<Self>) {
        if self.portfolio_sort_key == key {
            self.portfolio_sort_desc = !self.portfolio_sort_desc;
        } else {
            self.portfolio_sort_key = key;
            self.portfolio_sort_desc = !matches!(key, PortfolioSortKey::Symbol | PortfolioSortKey::Name);
        }
        cx.notify();
    }

    pub fn current_thread_key(&self) -> ThreadKey {
        match self.ui_prefs.side_panel_scope {
            SidePanelScope::PerView => ThreadKey::Page(self.active_page),
            SidePanelScope::Shared => ThreadKey::Shared,
        }
    }

    pub fn current_thread_messages(&self) -> &[ChatMessage] {
        self.advisor_threads
            .get(&self.current_thread_key())
            .map(Vec::as_slice)
            .unwrap_or(&[])
    }

    fn save_current_input_draft(&mut self, key: ThreadKey, cx: &App) {
        let text = self.advisor_input.read(cx).text().to_string();
        if text.is_empty() {
            self.advisor_drafts.remove(&key);
        } else {
            self.advisor_drafts.insert(key, text);
        }
    }

    fn restore_input_draft(&mut self, key: ThreadKey, cx: &mut Context<Self>) {
        let next_draft = self.advisor_drafts.get(&key).cloned().unwrap_or_default();
        self.advisor_input
            .update(cx, |input, cx| input.set_text(next_draft, cx));
    }

    pub fn navigate_to(&mut self, page: ActivePage, cx: &mut Context<Self>) {
        let prev_key = self.current_thread_key();
        self.save_current_input_draft(prev_key, cx);
        self.active_page = page;
        self.side_panel_expanded = false;
        self.mute_active_view_chip = false;
        self.context_picker_open = false;
        let next_key = self.current_thread_key();
        if next_key != prev_key {
            self.restore_input_draft(next_key, cx);
        }
        cx.notify();
    }

    pub fn toggle_side_panel(&mut self, cx: &mut Context<Self>) {
        self.ui_prefs.side_panel_open = !self.ui_prefs.side_panel_open;
        if !self.ui_prefs.side_panel_open {
            self.side_panel_expanded = false;
            self.context_picker_open = false;
        }
        self.save_ui_preferences();
        cx.notify();
    }

    pub fn toggle_side_panel_expanded(&mut self, cx: &mut Context<Self>) {
        self.ui_prefs.side_panel_open = true;
        self.side_panel_expanded = !self.side_panel_expanded;
        self.save_ui_preferences();
        cx.notify();
    }

    pub fn set_side_panel_scope(&mut self, scope: SidePanelScope, cx: &mut Context<Self>) {
        if self.ui_prefs.side_panel_scope == scope {
            return;
        }
        let prev_key = self.current_thread_key();
        self.save_current_input_draft(prev_key, cx);
        self.ui_prefs.side_panel_scope = scope;
        let next_key = self.current_thread_key();
        self.restore_input_draft(next_key, cx);
        self.save_ui_preferences();
        cx.notify();
    }

    pub fn set_side_panel_mode(&mut self, mode: SidePanelMode, cx: &mut Context<Self>) {
        if self.side_panel_mode != mode {
            self.side_panel_mode = mode;
            cx.notify();
        }
    }

    pub fn pin_context_chip(&mut self, chip: ContextChip, cx: &mut Context<Self>) {
        if !self.pinned_context_chips.contains(&chip) {
            self.pinned_context_chips.push(chip);
            cx.notify();
        }
    }

    pub fn unpin_context_chip(&mut self, chip: &ContextChip, cx: &mut Context<Self>) {
        let prev = self.pinned_context_chips.len();
        self.pinned_context_chips.retain(|c| c != chip);
        if self.pinned_context_chips.len() != prev {
            cx.notify();
        }
    }

    pub fn toggle_context_chip(&mut self, chip: ContextChip, cx: &mut Context<Self>) {
        if self.pinned_context_chips.contains(&chip) {
            self.pinned_context_chips.retain(|c| c != &chip);
        } else {
            self.pinned_context_chips.push(chip);
        }
        cx.notify();
    }

    pub fn set_mute_active_view_chip(&mut self, muted: bool, cx: &mut Context<Self>) {
        if self.mute_active_view_chip != muted {
            self.mute_active_view_chip = muted;
            cx.notify();
        }
    }

    pub fn toggle_context_picker(&mut self, cx: &mut Context<Self>) {
        self.context_picker_open = !self.context_picker_open;
        cx.notify();
    }

    pub fn known_symbol_candidates(&self) -> Vec<(String, String)> {
        let mut out = Vec::new();
        let mut seen = HashSet::new();
        if let Some(a) = &self.analytics {
            for h in &a.holdings {
                if seen.insert(h.symbol.clone()) {
                    out.push((h.symbol.clone(), h.name.clone()));
                }
            }
        }
        for w in &self.watchlist {
            if seen.insert(w.symbol.clone()) {
                out.push((w.symbol.clone(), w.name.clone()));
            }
        }
        out
    }

    pub fn apply_mention_suggestion(&mut self, chip: ContextChip, cx: &mut Context<Self>) {
        self.pin_context_chip(chip, cx);
        let cur = self.advisor_input.read(cx).text().to_string();
        let stripped = strip_trailing_mention_token(&cur);
        let key = self.current_thread_key();
        if stripped.is_empty() {
            self.advisor_drafts.remove(&key);
        } else {
            self.advisor_drafts.insert(key, stripped.clone());
        }
        self.advisor_input
            .update(cx, |input, cx| input.set_text(stripped, cx));
        cx.notify();
    }

    pub fn clear_current_thread(&mut self, cx: &mut Context<Self>) {
        let key = self.current_thread_key();
        self.advisor_threads.remove(&key);
        if self.active_chat_thread != Some(key) && !self.is_chatting {
            self.advisor_streaming.clear();
        }
        self.persist_advisor_thread(key);
        cx.notify();
    }

    fn persist_advisor_thread(&self, key: ThreadKey) {
        if let Ok(store) = Storage::open(&self.config.storage.db_path) {
            match self.advisor_threads.get(&key) {
                Some(msgs) if !msgs.is_empty() => {
                    let _ = store.save_advisor_thread(&key.storage_key(), msgs);
                }
                _ => {
                    let _ = store.delete_advisor_thread(&key.storage_key());
                }
            }
        }
    }

    pub fn memory_dir(&self) -> std::path::PathBuf {
        self.config
            .storage
            .db_path
            .parent()
            .filter(|p| !p.as_os_str().is_empty())
            .unwrap_or_else(|| std::path::Path::new("data"))
            .join("memory")
    }

    pub fn sync_memories_to_disk(&self) {
        let dir = self.memory_dir();
        if let Err(e) = std::fs::create_dir_all(&dir) {
            warn!("메모리 디렉토리 생성 실패: {e}");
            return;
        }
        for mem in &self.memories {
            let path = dir.join(format!("{}.md", mem.slug));
            if let Err(e) = std::fs::write(&path, &mem.content_md) {
                warn!("메모리 파일 저장 실패 ({}): {e}", path.display());
            }
        }
    }

    pub fn reload_memories_from_disk(&mut self, cx: &mut Context<Self>) {
        let dir = self.memory_dir();
        let mut updated_count = 0usize;
        if let Ok(store) = Storage::open(&self.config.storage.db_path) {
            for mem in &mut self.memories {
                let path = dir.join(format!("{}.md", mem.slug));
                if let Ok(disk_text) = std::fs::read_to_string(&path) {
                    if disk_text != mem.content_md {
                        mem.content_md = disk_text;
                        mem.updated_at = Utc::now();
                        let _ = store.upsert_investment_memory(mem);
                        updated_count += 1;
                    }
                }
            }
        }
        if updated_count > 0 {
            self.set_status(
                false,
                format!("디스크 .md 파일에서 메모리 {updated_count}건을 불러왔습니다."),
                cx,
            );
        } else {
            self.set_status(false, "디스크 .md 파일과 이미 동기화되어 있습니다.", cx);
        }
    }

    pub fn open_memory_note(&mut self, id: Uuid, cx: &mut Context<Self>) {
        self.selected_memory_id = Some(id);
        self.navigate_to(ActivePage::Memory, cx);
    }

    pub fn select_memory(&mut self, id: Uuid, cx: &mut Context<Self>) {
        self.selected_memory_id = Some(id);
        cx.notify();
    }

    pub fn set_memory_view_mode(&mut self, mode: MemoryViewMode, cx: &mut Context<Self>) {
        if self.memory_view_mode != mode {
            self.memory_view_mode = mode;
            cx.notify();
        }
    }

    pub fn set_memory_new_category(&mut self, cat: MemoryCategory, cx: &mut Context<Self>) {
        if self.memory_new_category != cat {
            self.memory_new_category = cat;
            cx.notify();
        }
    }

    pub fn toggle_memory_enabled(&mut self, id: Uuid, cx: &mut Context<Self>) {
        if let Some(mem) = self.memories.iter_mut().find(|m| m.id == id) {
            mem.enabled = !mem.enabled;
            mem.updated_at = Utc::now();
            let cloned = mem.clone();
            if let Ok(store) = Storage::open(&self.config.storage.db_path) {
                let _ = store.upsert_investment_memory(&cloned);
            }
            self.set_status(
                false,
                format!(
                    "'{}' AI 자동 참조 → {}",
                    cloned.title,
                    if cloned.enabled { "켜짐" } else { "꺼짐" }
                ),
                cx,
            );
        }
    }

    pub fn append_line_to_selected_memory(&mut self, line: String, cx: &mut Context<Self>) {
        let trimmed = line.trim();
        if trimmed.is_empty() {
            return;
        }
        let Some(sel_id) = self.selected_memory_id else {
            self.set_status(true, "선택된 투자 메모리가 없습니다.", cx);
            return;
        };
        let formatted = if trimmed.starts_with('#') || trimmed.starts_with('-') || trimmed.starts_with('*') {
            trimmed.to_string()
        } else {
            format!("- {trimmed}")
        };
        if let Some(mem) = self.memories.iter_mut().find(|m| m.id == sel_id) {
            if !mem.content_md.ends_with('\n') && !mem.content_md.is_empty() {
                mem.content_md.push('\n');
            }
            mem.content_md.push_str(&formatted);
            mem.updated_at = Utc::now();
            let cloned = mem.clone();
            if let Ok(store) = Storage::open(&self.config.storage.db_path) {
                let _ = store.upsert_investment_memory(&cloned);
            }
            self.sync_memories_to_disk();
            self.set_status(false, format!("'{}'에 항목을 추가했습니다.", cloned.title), cx);
        }
    }

    pub fn remove_line_from_selected_memory(&mut self, line_idx: usize, cx: &mut Context<Self>) {
        let Some(sel_id) = self.selected_memory_id else {
            return;
        };
        if let Some(mem) = self.memories.iter_mut().find(|m| m.id == sel_id) {
            let mut lines: Vec<String> = mem.content_md.lines().map(str::to_string).collect();
            if line_idx < lines.len() {
                lines.remove(line_idx);
                mem.content_md = lines.join("\n");
                mem.updated_at = Utc::now();
                let cloned = mem.clone();
                if let Ok(store) = Storage::open(&self.config.storage.db_path) {
                    let _ = store.upsert_investment_memory(&cloned);
                }
                self.sync_memories_to_disk();
                cx.notify();
            }
        }
    }

    pub fn create_memory_note(&mut self, cx: &mut Context<Self>) {
        let title = self.memory_new_title_input.read(cx).text().trim().to_string();
        if title.is_empty() {
            self.set_status(true, "새 메모 제목을 입력하세요.", cx);
            return;
        }
        let symbol_raw = self
            .memory_new_symbol_input
            .read(cx)
            .text()
            .trim()
            .to_ascii_uppercase();
        let symbol = if symbol_raw.is_empty() {
            None
        } else {
            Some(symbol_raw)
        };
        let mut slug = InvestmentMemory::sanitize_slug(&title);
        if self.memories.iter().any(|m| m.slug == slug) {
            slug = format!("{slug}-{}", &Uuid::new_v4().to_string()[..4]);
        }

        let new_mem = InvestmentMemory {
            id: Uuid::new_v4(),
            slug,
            title: title.clone(),
            category: self.memory_new_category,
            symbol: symbol.clone(),
            content_md: format!("# {title}\n\n- 투자 판단 근거 및 관찰 사항을 기록하세요."),
            enabled: true,
            updated_at: Utc::now(),
        };

        match Storage::open(&self.config.storage.db_path) {
            Ok(store) => match store.upsert_investment_memory(&new_mem) {
                Ok(()) => {
                    self.memory_new_title_input
                        .update(cx, |s, cx| s.set_text("", cx));
                    self.memory_new_symbol_input
                        .update(cx, |s, cx| s.set_text("", cx));
                    self.selected_memory_id = Some(new_mem.id);
                    self.memories.insert(0, new_mem);
                    self.sync_memories_to_disk();
                    self.set_status(false, format!("투자 메모리 '{title}'을(를) 생성했습니다."), cx);
                }
                Err(e) => self.set_status(true, format!("메모 생성 실패: {e}"), cx),
            },
            Err(e) => self.set_status(true, format!("DB 오류: {e}"), cx),
        }
    }

    pub fn delete_memory_note(&mut self, id: Uuid, cx: &mut Context<Self>) {
        let slug_opt = self
            .memories
            .iter()
            .find(|m| m.id == id)
            .map(|m| m.slug.clone());
        match Storage::open(&self.config.storage.db_path) {
            Ok(store) => match store.delete_investment_memory(id) {
                Ok(true) => {
                    self.memories.retain(|m| m.id != id);
                    if self.selected_memory_id == Some(id) {
                        self.selected_memory_id = self.memories.first().map(|m| m.id);
                    }
                    if let Some(slug) = slug_opt {
                        let _ = std::fs::remove_file(self.memory_dir().join(format!("{slug}.md")));
                    }
                    self.set_status(false, "투자 메모리를 삭제했습니다.", cx);
                }
                Ok(false) => self.set_status(true, "삭제할 메모리를 찾지 못했습니다.", cx),
                Err(e) => self.set_status(true, format!("메모 삭제 실패: {e}"), cx),
            },
            Err(e) => self.set_status(true, format!("DB 오류: {e}"), cx),
        }
    }

    pub fn save_chat_message_to_memory(
        &mut self,
        thread_key: ThreadKey,
        msg_idx: usize,
        cx: &mut Context<Self>,
    ) {
        let content_opt = self
            .advisor_threads
            .get(&thread_key)
            .and_then(|msgs| msgs.get(msg_idx))
            .map(|m| m.content.clone());
        let Some(raw) = content_opt else {
            return;
        };

        let snippet: String = raw
            .lines()
            .map(str::trim)
            .filter(|l| !l.is_empty())
            .take(5)
            .collect::<Vec<_>>()
            .join(" ")
            .chars()
            .take(400)
            .collect();
        let stamp = chrono::Local::now().format("%Y-%m-%d %H:%M");
        let entry = format!("\n## [{stamp}] AI 어드바이저 인사이트\n- {snippet}");

        let target_idx = self
            .memories
            .iter()
            .position(|m| m.slug == "journal")
            .or_else(|| (!self.memories.is_empty()).then_some(0));

        if let Some(idx) = target_idx {
            let mem = &mut self.memories[idx];
            mem.content_md.push_str(&entry);
            mem.updated_at = Utc::now();
            let cloned = mem.clone();
            if let Ok(store) = Storage::open(&self.config.storage.db_path) {
                let _ = store.upsert_investment_memory(&cloned);
            }
            self.sync_memories_to_disk();
            self.set_status(false, format!("'{}'에 인사이트를 저장했습니다.", cloned.title), cx);
        } else {
            self.set_status(true, "저장할 투자 메모리가 없습니다.", cx);
        }
    }

    fn build_enabled_memories_prompt_block(&self) -> Option<String> {
        let enabled: Vec<&InvestmentMemory> =
            self.memories.iter().filter(|m| m.enabled).collect();
        if enabled.is_empty() {
            return None;
        }
        let mut out = String::from("## 사용자 투자 메모리 (Markdown — 반드시 참조)\n");
        let mut total_chars = 0usize;
        for mem in enabled {
            let sym_tag = mem
                .symbol
                .as_deref()
                .map(|s| format!(" [{s}]"))
                .unwrap_or_default();
            let section = format!(
                "### {} ({}{})\n{}\n\n",
                mem.title,
                mem.category.label_ko(),
                sym_tag,
                mem.content_md.trim()
            );
            if total_chars + section.chars().count() > 4000 {
                break;
            }
            total_chars += section.chars().count();
            out.push_str(&section);
        }
        Some(out)
    }

    pub fn open_strategy_horizon(&mut self, horizon: StrategyHorizon, cx: &mut Context<Self>) {
        self.selected_horizon = horizon;
        self.navigate_to(ActivePage::Strategy, cx);
    }

    pub fn toggle_inspector_collapsed(&mut self, cx: &mut Context<Self>) {
        self.inspector_collapsed = !self.inspector_collapsed;
        cx.notify();
    }

    pub fn open_holding_drawer(&mut self, symbol: String, cx: &mut Context<Self>) {
        let already_cached = self.candles_cache.contains_key(&symbol);
        self.drawer_symbol = Some(symbol.clone());
        self.selected_symbol = Some(symbol.clone());
        cx.notify();
        if !already_cached {
            self.fetch_candles_for_symbol(symbol, false, cx);
        }
    }

    pub fn close_holding_drawer(&mut self, cx: &mut Context<Self>) {
        self.drawer_symbol = None;
        cx.notify();
    }

    pub fn toggle_command_palette(&mut self, cx: &mut Context<Self>) {
        self.command_palette_open = !self.command_palette_open;
        cx.notify();
    }

    pub fn run_command_palette_item(
        &mut self,
        value: &str,
        window: &Window,
        cx: &mut Context<Self>,
    ) {
        self.recent_commands.retain(|c| c != value);
        self.recent_commands.insert(0, value.to_string());
        self.recent_commands.truncate(6);
        self.command_palette_open = false;

        match value {
            "nav:dashboard" => self.navigate_to(ActivePage::Dashboard, cx),
            "nav:charts" => self.navigate_to(ActivePage::Charts, cx),
            "nav:portfolio" => self.navigate_to(ActivePage::Portfolio, cx),
            "nav:quant" => self.navigate_to(ActivePage::QuantLab, cx),
            "nav:strategy" => self.navigate_to(ActivePage::Strategy, cx),
            "nav:memory" => self.navigate_to(ActivePage::Memory, cx),
            "nav:advisor" | "act:side_panel" => {
                self.ui_prefs.side_panel_open = true;
                self.side_panel_expanded = true;
                self.save_ui_preferences();
                cx.notify();
            }
            "nav:settings" => self.navigate_to(ActivePage::Settings, cx),
            "act:activity" => self.toggle_activity_view(cx),
            "act:toggle_side_panel" => self.toggle_side_panel(cx),
            "act:refresh" => self.refresh_portfolio(cx),
            "act:theme" => self.cycle_theme_preference(window, cx),
            "act:daily" => {
                self.navigate_to(ActivePage::Strategy, cx);
                self.run_strategy_analysis(StrategyHorizon::Daily, cx);
            }
            other if other.starts_with("sym:") => {
                let sym = other.trim_start_matches("sym:").to_string();
                if self.active_page == ActivePage::Charts {
                    self.assign_symbol_to_active_slot(sym, cx);
                } else {
                    self.open_holding_drawer(sym, cx);
                }
            }
            _ => cx.notify(),
        }
    }

    pub fn set_ui_density(&mut self, density: UiDensity, cx: &mut Context<Self>) {
        self.ui_prefs.density = density;
        let mapped = Self::to_ely_density(density);
        Theme::update(cx, |theme| {
            theme.density = mapped;
        });
        self.save_ui_preferences();
        self.set_status(
            false,
            format!("화면 밀도 → {} (자동 저장됨)", density.label_ko()),
            cx,
        );
    }

    pub fn toggle_high_contrast(&mut self, cx: &mut Context<Self>) {
        self.ui_prefs.high_contrast = !self.ui_prefs.high_contrast;
        let cur_mode = cx.theme().mode();
        crate::theme::install_pbai_theme(
            cur_mode,
            Self::to_ely_density(self.ui_prefs.density),
            self.ui_prefs.high_contrast,
            self.ui_prefs.color_blind_safe,
            false,
            cx,
        );
        self.save_ui_preferences();
        self.set_status(
            false,
            format!(
                "고대비 모드 → {}",
                if self.ui_prefs.high_contrast { "켜짐" } else { "꺼짐" }
            ),
            cx,
        );
    }

    pub fn toggle_color_blind_safe(&mut self, cx: &mut Context<Self>) {
        self.ui_prefs.color_blind_safe = !self.ui_prefs.color_blind_safe;
        let cur_mode = cx.theme().mode();
        crate::theme::install_pbai_theme(
            cur_mode,
            Self::to_ely_density(self.ui_prefs.density),
            self.ui_prefs.high_contrast,
            self.ui_prefs.color_blind_safe,
            false,
            cx,
        );
        self.save_ui_preferences();
        self.set_status(
            false,
            format!(
                "색맹 친화 차트 팔레트 → {}",
                if self.ui_prefs.color_blind_safe { "켜짐" } else { "꺼짐" }
            ),
            cx,
        );
    }

    pub fn toggle_sidebar_collapsed(&mut self, cx: &mut Context<Self>) {
        self.ui_prefs.sidebar_collapsed = !self.ui_prefs.sidebar_collapsed;
        self.save_ui_preferences();
        cx.notify();
    }

    pub fn toggle_data_source(&mut self, cx: &mut Context<Self>) {
        self.data_source = match self.data_source {
            DataSource::Live => DataSource::Mock,
            DataSource::Mock => DataSource::Live,
        };
        self.candles_cache.clear();
        self.loading_symbols.clear();
        self.is_loading_candles = false;
        self.reload_snapshots_for_source();
        let label = match self.data_source {
            DataSource::Live => "실계좌(LIVE) 모드로 전환되었습니다.",
            DataSource::Mock => "시뮬레이션(MOCK) 모드로 전환되었습니다.",
        };
        self.set_status(false, label, cx);
    }

    pub fn reload_env(&mut self, cx: &mut Context<Self>) {
        match AppConfig::from_env() {
            Ok(new_cfg) => {
                // Keep session key override if `.env` didn't specify one.
                let prev_claude = self.config.claude.api_key.clone();
                let prev_openai = self.config.openai.api_key.clone();
                self.config = new_cfg;
                if self.config.claude.api_key.is_none() {
                    self.config.claude.api_key = prev_claude;
                }
                if self.config.openai.api_key.is_none() {
                    self.config.openai.api_key = prev_openai;
                }
                if self.config.toss.is_configured() && self.data_source == DataSource::Mock {
                    self.data_source = DataSource::Live;
                    self.reload_snapshots_for_source();
                }
                self.set_status(false, ".env 설정을 다시 불러왔습니다.", cx);
            }
            Err(e) => {
                self.set_status(true, format!(".env 로드 실패: {e}"), cx);
            }
        }
    }

    pub fn apply_session_claude_key(&mut self, cx: &mut Context<Self>) {
        let key = self.claude_key_input.read(cx).text().trim().to_string();
        if key.is_empty() {
            self.set_status(true, "적용할 Claude API 키를 입력하세요.", cx);
            return;
        }
        self.config.claude.api_key = Some(SecretString::from(key));
        self.claude_key_input
            .update(cx, |input, cx| input.set_text("", cx));
        self.set_status(
            false,
            "세션 메모리에 Claude API 키를 적용했습니다 (디스크 미저장).",
            cx,
        );
    }

    pub fn apply_session_openai_key(&mut self, cx: &mut Context<Self>) {
        let key = self.openai_key_input.read(cx).text().trim().to_string();
        if key.is_empty() {
            self.set_status(true, "적용할 OpenAI GPT API 키를 입력하세요.", cx);
            return;
        }
        self.config.openai.api_key = Some(SecretString::from(key));
        self.openai_key_input
            .update(cx, |input, cx| input.set_text("", cx));
        self.set_status(
            false,
            "세션 메모리에 OpenAI GPT 서브에이전트 키를 적용했습니다.",
            cx,
        );
    }

    pub fn dismiss_progress(&mut self, cx: &mut Context<Self>) {
        self.active_progress = None;
        cx.notify();
    }

    pub fn test_toss_connection(&mut self, cx: &mut Context<Self>) {
        let cfg = self.config.toss.clone();
        let (tx, rx) = async_channel::bounded::<Result<String, String>>(1);

        self.bridge.spawn(async move {
            let res = match LiveTossClient::new(cfg) {
                Ok(client) => match client.list_accounts().await {
                    Ok(accs) => Ok(format!("토스증권 연결 성공 (계좌 {}개 확인)", accs.len())),
                    Err(e) => Err(format!("토스증권 연결 실패: {e}")),
                },
                Err(e) => Err(format!("토스 키 미설정: {e}")),
            };
            let _ = tx.send(res).await;
        });

        cx.spawn(async move |this, cx| {
            if let Ok(res) = rx.recv().await {
                let _ = this.update(cx, |app, cx| match res {
                    Ok(msg) => app.set_status(false, msg, cx),
                    Err(err) => app.set_status(true, err, cx),
                });
            }
        })
        .detach();
    }

    pub fn refresh_portfolio(&mut self, cx: &mut Context<Self>) {
        if self.is_fetching {
            return;
        }
        self.is_fetching = true;
        cx.notify();

        let source = self.data_source;
        let toss_cfg = self.config.toss.clone();
        let db_path = self.config.storage.db_path.clone();
        let overrides = self.overrides.clone();
        let ips = self.ips.clone();

        enum FetchMsg {
            Progress(ProgressSnapshot),
            Done(Result<(PortfolioSnapshot, PortfolioAnalytics), String>),
        }

        let (tx, rx) = async_channel::unbounded::<FetchMsg>();
        let (tx_prog, rx_prog) = async_channel::unbounded::<ProgressSnapshot>();

        let tx_fwd = tx.clone();
        self.bridge.spawn(async move {
            while let Ok(snap) = rx_prog.recv().await {
                if tx_fwd.send(FetchMsg::Progress(snap)).await.is_err() {
                    break;
                }
            }
        });

        self.bridge.spawn(async move {
            let hook: Arc<dyn ProgressHook> = Arc::new(ChannelProgressHook(tx_prog));
            let mut tracker = ProcessTracker::new(
                PipelineKind::PortfolioSync,
                "포트폴리오 계좌 동기화",
                &[
                    ("provider", "API 클라이언트 준비"),
                    ("fetch", "보유종목·예수금·환율 조회"),
                    ("analytics", "2-Track 정량 계산"),
                    ("save", "SQLite 스냅샷 저장"),
                ],
                hook,
            );

            let result = async {
                tracker.start_stage(0, Some(if source == DataSource::Live { "LIVE" } else { "MOCK" }.to_string()));
                let provider: Arc<dyn TossDataProvider> = match source {
                    DataSource::Mock => Arc::new(MockTossClient::new(toss_cfg.default_usd_krw_rate)),
                    DataSource::Live => {
                        Arc::new(LiveTossClient::new(toss_cfg).map_err(|e| {
                            tracker.fail_stage(0, e.to_string());
                            e.to_string()
                        })?)
                    }
                };
                tracker.complete_stage(0, None);

                tracker.start_stage(1, None);
                let snap = provider
                    .fetch_portfolio_snapshot(&overrides)
                    .await
                    .map_err(|e| {
                        tracker.fail_stage(1, e.to_string());
                        e.to_string()
                    })?;
                tracker.complete_stage(1, Some(format!("{}종목", snap.holdings.len())));

                tracker.start_stage(2, None);
                let store = Storage::open(&db_path).map_err(|e| {
                    tracker.fail_stage(2, e.to_string());
                    e.to_string()
                })?;
                let prior = store.snapshot_before(source, snap.captured_at).ok().flatten();
                let analytics = compute_analytics(&snap, &ips, prior.as_ref());
                tracker.complete_stage(2, None);

                tracker.start_stage(3, None);
                store.save_snapshot(&snap).map_err(|e| {
                    tracker.fail_stage(3, e.to_string());
                    e.to_string()
                })?;
                tracker.complete_stage(3, None);
                tracker.finish(Some("포트폴리오 업데이트 완료".to_string()));
                Ok::<_, String>((snap, analytics))
            }
            .await;

            let _ = tx.send(FetchMsg::Done(result)).await;
        });

        cx.spawn(async move |this, cx| {
            while let Ok(msg) = rx.recv().await {
                match msg {
                    FetchMsg::Progress(p) => {
                        let _ = this.update(cx, |app, cx| {
                            app.set_progress(p, cx);
                        });
                    }
                    FetchMsg::Done(res) => {
                        let _ = this.update(cx, |app, cx| {
                            app.is_fetching = false;
                            match res {
                                // Saved either way; shown only if the source was not switched meanwhile.
                                Ok((snap, _)) if snap.source != Some(app.data_source) => {
                                    app.set_status(
                                        false,
                                        "다른 모드에서 시작한 조회가 끝나 저장만 했습니다.",
                                        cx,
                                    );
                                }
                                Ok((snap, analytics)) => {
                                    app.latest_snapshot = Some(snap.clone());
                                    app.snapshot_history.insert(0, snap);
                                    if app.snapshot_history.len() > 60 {
                                        app.snapshot_history.truncate(60);
                                    }
                                    app.analytics = Some(analytics);
                                    app.recompute_core_engines();
                                    app.seed_chart_slots_from_analytics();
                                    let label = if app.data_source == DataSource::Live {
                                        "실계좌"
                                    } else {
                                        "MOCK"
                                    };
                                    app.set_status(
                                        false,
                                        format!("{label} 계좌 스냅샷을 업데이트했습니다."),
                                        cx,
                                    );
                                }
                                Err(err) => {
                                    app.set_status(true, format!("조회 실패: {err}"), cx);
                                }
                            }
                        });
                        break;
                    }
                }
            }
        })
        .detach();
    }

    pub fn run_strategy_analysis(&mut self, horizon: StrategyHorizon, cx: &mut Context<Self>) {
        if self.is_analyzing {
            return;
        }
        let Some(analytics) = self.analytics.clone() else {
            self.set_status(true, "먼저 계좌 스냅샷을 조회하세요.", cx);
            return;
        };

        let claude_cfg = self.config.claude.clone();
        if let Err(e) = claude_cfg.require_api_key() {
            self.set_status(
                true,
                format!("{e} — 설정 화면에서 오늘의 Claude API 키를 입력하세요."),
                cx,
            );
            return;
        }

        let mut upper_reports = Vec::new();
        for upper_h in horizon.upper_horizons() {
            if let Some(r) = self.reports_by_horizon.get(&upper_h) {
                upper_reports.push(r.clone());
            }
        }
        let latest_same = self.reports_by_horizon.get(&horizon).cloned();

        let role = AgentRole::from_horizon(horizon);
        let profile = self.agent_policy.profile_for(role);
        let subagent_profile = self.agent_policy.profile_for(AgentRole::ClassifierSummarizer);
        let openai_cfg = self.config.openai.clone();
        let ips = self.ips.clone();
        let quant_report = self.quant_report.clone();
        let rebalance_plan = self.rebalance_plan.clone();
        let memories_note = self.build_enabled_memories_prompt_block();

        self.selected_horizon = horizon;
        self.is_analyzing = true;
        self.streaming_text.clear();
        cx.notify();

        enum StreamMsg {
            Progress(ProgressSnapshot),
            Meta {
                pipeline_id: Uuid,
                horizon: StrategyHorizon,
                main_model: String,
                subagent_model: String,
            },
            SubagentBrief {
                pipeline_id: Uuid,
                model_id: String,
                brief: String,
                input_tokens: u64,
                output_tokens: u64,
            },
            Chunk(String),
            Done {
                pipeline_id: Uuid,
                result: Result<StrategyReport, String>,
            },
        }

        let db_path = self.config.storage.db_path.clone();
        let (tx, rx) = async_channel::unbounded::<StreamMsg>();
        let (tx_prog, rx_prog) = async_channel::unbounded::<ProgressSnapshot>();

        let tx_fwd = tx.clone();
        self.bridge.spawn(async move {
            while let Ok(snap) = rx_prog.recv().await {
                if tx_fwd.send(StreamMsg::Progress(snap)).await.is_err() {
                    break;
                }
            }
        });

        self.bridge.spawn(async move {
            let hook: Arc<dyn ProgressHook> = Arc::new(ChannelProgressHook(tx_prog));
            let mut tracker = ProcessTracker::new(
                PipelineKind::StrategyAnalysis,
                format!("{} 전략 에이전트 파이프라인", horizon.label_ko()),
                &[
                    ("context", "상위 전략·IPS 정리"),
                    ("subagent", "서브에이전트 사전 점검 (Claude/GPT)"),
                    ("claude", "Claude 메인 전략 스트리밍"),
                    ("save", "SQLite 리포트 저장"),
                ],
                hook,
            );
            let pipeline_id = tracker.pipeline_id();
            let _ = tx
                .send(StreamMsg::Meta {
                    pipeline_id,
                    horizon,
                    main_model: profile.model_id.clone(),
                    subagent_model: subagent_profile.model_id.clone(),
                })
                .await;

            tracker.start_stage(0, Some(format!("상위전략 {}건", upper_reports.len())));
            tracker.complete_stage(0, None);

            let subagent_brief = if claude_cfg.is_configured() || openai_cfg.is_configured() {
                tracker.start_stage(
                    1,
                    Some(format!(
                        "{} ({})",
                        subagent_profile.model_id,
                        subagent_profile.provider.label_ko()
                    )),
                );
                match run_subagent_preanalysis(
                    &claude_cfg,
                    &openai_cfg,
                    &subagent_profile,
                    &analytics,
                    &ips,
                    horizon,
                    quant_report.as_ref(),
                    rebalance_plan.as_ref(),
                )
                .await
                {
                    Ok(res) => {
                        let fb_tag = if res.used_fallback { " [폴백]" } else { "" };
                        tracker.complete_stage(
                            1,
                            Some(format!(
                                "{} · tokens {}/{}{}",
                                res.model_id, res.input_tokens, res.output_tokens, fb_tag
                            )),
                        );
                        let _ = tx
                            .send(StreamMsg::SubagentBrief {
                                pipeline_id,
                                model_id: res.model_id,
                                brief: res.brief.clone(),
                                input_tokens: res.input_tokens,
                                output_tokens: res.output_tokens,
                            })
                            .await;
                        Some(res.brief)
                    }
                    Err(e) => {
                        tracker.skip_stage(1, format!("서브에이전트 생략: {e}"));
                        None
                    }
                }
            } else {
                tracker.skip_stage(1, "ANTHROPIC_API_KEY / OPENAI_API_KEY 모두 미설정 (건너뜀)");
                None
            };

            let ctx_payload = AnalysisContext {
                horizon,
                analytics,
                ips,
                upper_reports,
                latest_same_horizon_report: latest_same,
                quant_report,
                rebalance_plan,
                subagent_brief,
                user_note: memories_note,
            };

            tracker.start_stage(2, Some(format!("{} ({})", profile.model_id, profile.effort.as_str())));
            let outcome = match ClaudeClient::new(claude_cfg) {
                Ok(client) => {
                    let tx_chunk = tx.clone();
                    let mut streamed_chars = 0usize;
                    let mut last_bucket = 0usize;
                    match client
                        .analyze_streaming(&ctx_payload, &profile, |chunk| {
                            streamed_chars += chunk.len();
                            let bucket = streamed_chars / 250;
                            if bucket > last_bucket {
                                last_bucket = bucket;
                                let ratio = (streamed_chars as f32 / 3500.0).min(0.95);
                                tracker.update_stage_progress(
                                    2,
                                    ratio,
                                    Some(format!("수신 {streamed_chars} chars")),
                                );
                            }
                            let _ = tx_chunk.try_send(StreamMsg::Chunk(chunk.to_string()));
                        })
                        .await
                    {
                        Ok(report) => {
                            tracker.complete_stage(
                                2,
                                Some(format!("tokens {}/{}", report.input_tokens, report.output_tokens)),
                            );
                            tracker.start_stage(3, None);
                            match Storage::open(&db_path) {
                                Ok(mut store) => match store.save_strategy_report(&report) {
                                    Ok(()) => {
                                        tracker.complete_stage(3, None);
                                        tracker.finish(Some(format!(
                                            "액션 {}건 생성",
                                            report.actions.len()
                                        )));
                                        Ok(report)
                                    }
                                    Err(e) => {
                                        tracker.fail_stage(3, e.to_string());
                                        Err(format!("리포트 저장 실패: {e}"))
                                    }
                                },
                                Err(e) => {
                                    tracker.fail_stage(3, e.to_string());
                                    Err(format!("DB 열기 실패: {e}"))
                                }
                            }
                        }
                        Err(e) => {
                            tracker.fail_stage(2, e.to_string());
                            Err(format!("Claude 분석 오류: {e}"))
                        }
                    }
                }
                Err(e) => {
                    tracker.fail_stage(2, e.to_string());
                    Err(e.to_string())
                }
            };
            let _ = tx
                .send(StreamMsg::Done {
                    pipeline_id,
                    result: outcome,
                })
                .await;
        });

        cx.spawn(async move |this, cx| {
            while let Ok(msg) = rx.recv().await {
                match msg {
                    StreamMsg::Progress(p) => {
                        let _ = this.update(cx, |app, cx| {
                            app.set_progress(p, cx);
                        });
                    }
                    StreamMsg::Meta {
                        pipeline_id,
                        horizon,
                        main_model,
                        subagent_model,
                    } => {
                        let _ = this.update(cx, |app, cx| {
                            if let Some(task) = app.agent_tasks.iter_mut().find(|t| t.id == pipeline_id) {
                                task.horizon = Some(horizon);
                                task.model_used = Some(main_model);
                                task.subagent_model = Some(subagent_model);
                                cx.notify();
                            }
                        });
                    }
                    StreamMsg::SubagentBrief {
                        pipeline_id,
                        model_id,
                        brief,
                        input_tokens,
                        output_tokens,
                    } => {
                        let _ = this.update(cx, |app, cx| {
                            if let Some(task) = app.agent_tasks.iter_mut().find(|t| t.id == pipeline_id) {
                                task.subagent_model = Some(model_id);
                                task.subagent_brief = Some(brief);
                                task.subagent_input_tokens = input_tokens;
                                task.subagent_output_tokens = output_tokens;
                                cx.notify();
                            }
                        });
                    }
                    StreamMsg::Chunk(chunk) => {
                        let _ = this.update(cx, |app, cx| {
                            app.streaming_text.push_str(&chunk);
                            cx.notify();
                        });
                    }
                    StreamMsg::Done {
                        pipeline_id,
                        result: res,
                    } => {
                        let _ = this.update(cx, |app, cx| {
                            app.is_analyzing = false;
                            match res {
                                Ok(report) => {
                                    if let Some(task) =
                                        app.agent_tasks.iter_mut().find(|t| t.id == pipeline_id)
                                    {
                                        task.horizon = Some(report.horizon);
                                        task.model_used = Some(report.model_used.clone());
                                        task.input_tokens = report.input_tokens;
                                        task.output_tokens = report.output_tokens;
                                        task.summary = Some(report.summary.clone());
                                        task.related_report_id = Some(report.id);
                                    }
                                    app.persist_agent_task_by_id(pipeline_id);
                                    app.reports_by_horizon.insert(report.horizon, report.clone());
                                    app.load_from_storage();
                                    app.set_status(
                                        false,
                                        format!(
                                            "{} 리포트 생성 완료 (액션 {}건, tokens {}/{})",
                                            report.horizon.label_ko(),
                                            report.actions.len(),
                                            report.input_tokens,
                                            report.output_tokens
                                        ),
                                        cx,
                                    );
                                }
                                Err(err) => {
                                    app.persist_agent_task_by_id(pipeline_id);
                                    app.set_status(true, err, cx);
                                }
                            }
                        });
                        break;
                    }
                }
            }
        })
        .detach();
    }

    pub fn update_action_status(
        &mut self,
        id: Uuid,
        status: ActionStatus,
        cx: &mut Context<Self>,
    ) {
        match Storage::open(&self.config.storage.db_path) {
            Ok(store) => match store.update_action_status(&id.to_string(), status, None) {
                Ok(_) => {
                    self.load_from_storage();
                    self.set_status(false, "액션 상태를 업데이트했습니다.", cx);
                }
                Err(e) => self.set_status(true, format!("상태 변경 실패: {e}"), cx),
            },
            Err(e) => self.set_status(true, format!("DB 오류: {e}"), cx),
        }
    }

    pub fn toggle_holding_fx_override(&mut self, symbol: &str, cx: &mut Context<Self>) {
        let Some(snap) = self.latest_snapshot.as_mut() else {
            return;
        };
        let Some(holding) = snap
            .holdings
            .iter_mut()
            .find(|h| h.symbol.eq_ignore_ascii_case(symbol))
        else {
            return;
        };

        let (next_track, next_class, next_fx) = match holding.fx_exposure {
            FxExposure::KrwUnhedgedGlobal => (
                Track::KrwTrack,
                AssetClass::KrListedGlobalEtf,
                FxExposure::KrwHedgedGlobal,
            ),
            FxExposure::KrwHedgedGlobal => (
                Track::KrwTrack,
                AssetClass::KrListedGlobalEtf,
                FxExposure::KrwUnhedgedGlobal,
            ),
            FxExposure::KrwPure => (
                Track::KrwTrack,
                AssetClass::KrListedGlobalEtf,
                FxExposure::KrwUnhedgedGlobal,
            ),
            FxExposure::UsdDirect => (
                Track::UsdDirectTrack,
                if holding.asset_class == AssetClass::UsEtf {
                    AssetClass::UsEquity
                } else {
                    AssetClass::UsEtf
                },
                FxExposure::UsdDirect,
            ),
        };

        holding.track = next_track;
        holding.asset_class = next_class;
        holding.fx_exposure = next_fx;

        let ov = AssetClassificationOverride {
            symbol: holding.symbol.clone(),
            track: next_track,
            asset_class: next_class,
            fx_exposure: next_fx,
            note: Some("UI 수동 지정".to_string()),
        };

        if let Ok(store) = Storage::open(&self.config.storage.db_path) {
            let _ = store.upsert_asset_override(&ov);
            let _ = store.save_snapshot(snap);
            if let Ok(list) = store.list_asset_overrides() {
                self.overrides = list;
            }
        }

        self.analytics = Some(compute_analytics(snap, &self.ips, None));
        self.recompute_core_engines();
        self.set_status(
            false,
            format!("{} 분류를 '{}'(으)로 변경했습니다.", symbol, next_fx.label()),
            cx,
        );
    }

    pub fn adjust_track_target(&mut self, delta_a: i64, cx: &mut Context<Self>) {
        let next_a = (self.ips.target_track_a_pct + Decimal::from(delta_a))
            .max(Decimal::ZERO)
            .min(Decimal::from(100));
        self.ips.target_track_a_pct = next_a;
        self.ips.target_track_b_pct = Decimal::from(100) - next_a;
        self.recompute_analytics_only();
        cx.notify();
    }

    pub fn adjust_monthly_contribution(&mut self, delta_krw: i64, cx: &mut Context<Self>) {
        self.ips.monthly_contribution_krw =
            (self.ips.monthly_contribution_krw + Decimal::from(delta_krw)).max(Decimal::ZERO);
        self.recompute_analytics_only();
        cx.notify();
    }

    pub fn adjust_fx_threshold(&mut self, high: bool, delta: i64, cx: &mut Context<Self>) {
        if high {
            self.ips.fx_high_threshold_krw =
                (self.ips.fx_high_threshold_krw + Decimal::from(delta)).max(Decimal::from(1000));
        } else {
            self.ips.fx_low_threshold_krw =
                (self.ips.fx_low_threshold_krw + Decimal::from(delta)).max(Decimal::from(900));
        }
        self.recompute_analytics_only();
        cx.notify();
    }

    pub fn save_ips(&mut self, cx: &mut Context<Self>) {
        match Storage::open(&self.config.storage.db_path) {
            Ok(store) => match store.save_ips_policy(&self.ips) {
                Ok(()) => {
                    self.recompute_analytics_only();
                    self.set_status(false, "투자정책서(IPS)를 저장했습니다.", cx);
                }
                Err(e) => self.set_status(true, format!("IPS 저장 실패: {e}"), cx),
            },
            Err(e) => self.set_status(true, format!("DB 오류: {e}"), cx),
        }
    }

    fn recompute_analytics_only(&mut self) {
        if let Some(snap) = &self.latest_snapshot {
            self.analytics = Some(compute_analytics(snap, &self.ips, None));
        }
        self.recompute_core_engines();
    }

    pub fn recompute_core_engines(&mut self) {
        let Some(a) = &self.analytics else {
            self.quant_report = None;
            self.rebalance_plan = None;
            self.rebalance_withheld = None;
            return;
        };

        let mut bars_map: BTreeMap<String, Vec<OhlcBar>> = BTreeMap::new();
        for (sym, dtos) in &self.candles_cache {
            let mut bars: Vec<OhlcBar> = dtos
                .iter()
                .rev()
                .map(|d| OhlcBar {
                    timestamp: d.timestamp.clone(),
                    open: d.open_price,
                    high: d.high_price,
                    low: d.low_price,
                    close: d.close_price,
                    volume: d.volume.unwrap_or(Decimal::ZERO),
                })
                .collect();
            if !bars.is_empty() {
                bars_map.insert(sym.clone(), std::mem::take(&mut bars));
            }
        }

        self.quant_report = Some(compute_portfolio_quant(a, &bars_map, dec!(3.5)));
        // A missing cash balance withholds the plan instead of planning against zero cash.
        match simulate_rebalance(
            a,
            &self.ips,
            &RebalanceRequest {
                new_cash_krw: self.rebalance_new_cash_krw,
                use_excess_cash: self.rebalance_use_excess_cash,
                mode: self.rebalance_mode,
                ..Default::default()
            },
        ) {
            Ok(plan) => {
                self.rebalance_plan = Some(plan);
                self.rebalance_withheld = None;
            }
            Err(withheld) => {
                self.rebalance_plan = None;
                self.rebalance_withheld = Some(withheld.reason);
            }
        }
    }

    pub fn fetch_all_holding_candles(&mut self, count: usize, cx: &mut Context<Self>) {
        if self.is_fetching_all_candles {
            return;
        }
        let Some(a) = &self.analytics else {
            self.set_status(true, "먼저 계좌 스냅샷을 조회하세요.", cx);
            return;
        };
        let symbols: Vec<String> = a.holdings.iter().map(|h| h.symbol.clone()).collect();
        if symbols.is_empty() {
            self.set_status(true, "일봉을 조회할 보유 종목이 없습니다.", cx);
            return;
        }

        self.is_fetching_all_candles = true;
        cx.notify();

        let source = self.data_source;
        let toss_cfg = self.config.toss.clone();

        enum BatchCandleMsg {
            Progress(ProgressSnapshot),
            Done(Result<Vec<(String, Vec<CandleDto>)>, String>),
        }

        let (tx, rx) = async_channel::unbounded::<BatchCandleMsg>();
        let (tx_prog, rx_prog) = async_channel::unbounded::<ProgressSnapshot>();
        let tx_fwd = tx.clone();
        self.bridge.spawn(async move {
            while let Ok(snap) = rx_prog.recv().await {
                if tx_fwd.send(BatchCandleMsg::Progress(snap)).await.is_err() {
                    break;
                }
            }
        });

        self.bridge.spawn(async move {
            let hook: Arc<dyn ProgressHook> = Arc::new(ChannelProgressHook(tx_prog));
            let mut tracker = ProcessTracker::new(
                PipelineKind::PortfolioSync,
                "전 종목 일봉 · 퀀트 데이터 동기화",
                &[
                    ("connect", "데이터 소스 준비"),
                    ("candles", "보유 종목 일봉 수집"),
                ],
                hook,
            );
            tracker.start_stage(0, None);
            let provider: Arc<dyn TossDataProvider> = match source {
                DataSource::Mock => Arc::new(MockTossClient::new(toss_cfg.default_usd_krw_rate)),
                DataSource::Live => match LiveTossClient::new(toss_cfg) {
                    Ok(c) => Arc::new(c),
                    Err(e) => {
                        let msg = e.to_string();
                        tracker.fail_stage(0, msg.clone());
                        let _ = tx.send(BatchCandleMsg::Done(Err(msg))).await;
                        return;
                    }
                },
            };
            tracker.complete_stage(0, None);

            let total = symbols.len();
            tracker.start_stage(1, Some(format!("0/{total}종목")));
            let mut results = Vec::with_capacity(total);
            let mut failed = 0usize;
            for (idx, sym) in symbols.iter().enumerate() {
                match provider.get_candles(sym, count).await {
                    Ok(bars) if !bars.is_empty() => results.push((sym.clone(), bars)),
                    _ => failed += 1,
                }
                let ratio = ((idx + 1) as f32 / total.max(1) as f32).min(0.99);
                tracker.update_stage_progress(1, ratio, Some(format!("{}/{total}", idx + 1)));
            }
            if results.is_empty() {
                let err = "일봉 데이터를 가져온 종목이 없습니다.".to_string();
                tracker.fail_stage(1, err.clone());
                let _ = tx.send(BatchCandleMsg::Done(Err(err))).await;
            } else {
                tracker.complete_stage(
                    1,
                    Some(format!("수집 {}종 (실패 {}종)", results.len(), failed)),
                );
                tracker.finish(Some("전 종목 일봉 동기화 완료".to_string()));
                let _ = tx.send(BatchCandleMsg::Done(Ok(results))).await;
            }
        });

        cx.spawn(async move |this, cx| {
            while let Ok(msg) = rx.recv().await {
                match msg {
                    BatchCandleMsg::Progress(p) => {
                        let _ = this.update(cx, |app, cx| {
                            app.set_progress(p, cx);
                        });
                    }
                    BatchCandleMsg::Done(res) => {
                        let _ = this.update(cx, |app, cx| {
                            app.is_fetching_all_candles = false;
                            match res {
                                Ok(entries) => {
                                    let count = entries.len();
                                    for (sym, bars) in entries {
                                        app.candles_cache.insert(sym, bars);
                                    }
                                    app.recompute_core_engines();
                                    app.set_status(
                                        false,
                                        format!("{count}종목 일봉 동기화 및 퀀트 지표 재계산 완료"),
                                        cx,
                                    );
                                }
                                Err(err) => {
                                    app.set_status(true, format!("일괄 일봉 동기화 실패: {err}"), cx);
                                }
                            }
                        });
                        break;
                    }
                }
            }
        })
        .detach();
    }

    pub fn adjust_rebalance_cash(&mut self, delta_krw: i64, cx: &mut Context<Self>) {
        let next = (self.rebalance_new_cash_krw + Decimal::from(delta_krw)).max(Decimal::ZERO);
        self.rebalance_new_cash_krw = next;
        self.recompute_core_engines();
        cx.notify();
    }

    pub fn reset_rebalance_cash_to_ips(&mut self, cx: &mut Context<Self>) {
        self.rebalance_new_cash_krw = self.ips.monthly_contribution_krw;
        self.recompute_core_engines();
        cx.notify();
    }

    pub fn set_rebalance_mode(&mut self, mode: RebalanceMode, cx: &mut Context<Self>) {
        self.rebalance_mode = mode;
        self.recompute_core_engines();
        cx.notify();
    }

    pub fn toggle_rebalance_excess_cash(&mut self, cx: &mut Context<Self>) {
        self.rebalance_use_excess_cash = !self.rebalance_use_excess_cash;
        self.recompute_core_engines();
        cx.notify();
    }

    pub fn save_current_rebalance_plan(&mut self, cx: &mut Context<Self>) {
        let Some(plan) = &self.rebalance_plan else {
            self.set_status(true, "저장할 리밸런싱 시뮬레이션 결과가 없습니다.", cx);
            return;
        };
        match Storage::open(&self.config.storage.db_path) {
            Ok(store) => match store.save_rebalance_plan(plan) {
                Ok(_) => {
                    if let Ok(plans) = store.list_rebalance_plans(10) {
                        self.rebalance_history = plans;
                    }
                    self.set_status(false, "리밸런싱 플랜을 SQLite에 저장했습니다.", cx);
                }
                Err(e) => self.set_status(true, format!("리밸런싱 플랜 저장 실패: {e}"), cx),
            },
            Err(e) => self.set_status(true, format!("DB 오류: {e}"), cx),
        }
    }

    pub fn set_backtest_schedule(&mut self, schedule: RebalanceSchedule, cx: &mut Context<Self>) {
        self.backtest_schedule = schedule;
        cx.notify();
    }

    pub fn adjust_backtest_dca(&mut self, delta_krw: i64, cx: &mut Context<Self>) {
        self.backtest_monthly_dca_krw =
            (self.backtest_monthly_dca_krw + Decimal::from(delta_krw)).max(Decimal::ZERO);
        cx.notify();
    }

    pub fn reset_backtest_dca(&mut self, cx: &mut Context<Self>, zero: bool) {
        self.backtest_monthly_dca_krw = if zero {
            Decimal::ZERO
        } else {
            self.ips.monthly_contribution_krw
        };
        cx.notify();
    }

    pub fn run_portfolio_backtest(&mut self, cx: &mut Context<Self>) {
        let Some(a) = &self.analytics else {
            self.set_status(true, "먼저 계좌 스냅샷을 조회하세요.", cx);
            return;
        };

        let mut bars_map: BTreeMap<String, Vec<OhlcBar>> = BTreeMap::new();
        for (sym, dtos) in &self.candles_cache {
            let bars: Vec<OhlcBar> = dtos
                .iter()
                .rev()
                .map(|d| OhlcBar {
                    timestamp: d.timestamp.clone(),
                    open: d.open_price,
                    high: d.high_price,
                    low: d.low_price,
                    close: d.close_price,
                    volume: d.volume.unwrap_or(Decimal::ZERO),
                })
                .collect();
            if bars.len() >= 2 {
                bars_map.insert(sym.clone(), bars);
            }
        }

        let mut raw_weights: BTreeMap<String, Decimal> = BTreeMap::new();
        let mut weight_sum = Decimal::ZERO;
        for h in &a.holdings {
            if bars_map.contains_key(&h.symbol) && h.portfolio_weight_pct > Decimal::ZERO {
                raw_weights.insert(h.symbol.clone(), h.portfolio_weight_pct);
                weight_sum += h.portfolio_weight_pct;
            }
        }
        if raw_weights.is_empty() || weight_sum <= Decimal::ZERO {
            self.set_status(
                true,
                "백테스트용 일봉 데이터가 부족합니다. 상단 [전 종목 일봉 동기화]를 먼저 실행하세요.",
                cx,
            );
            return;
        }

        let mut target_weights_pct = BTreeMap::new();
        for (sym, w) in raw_weights {
            let normalized = ((w * dec!(100)) / weight_sum).round_dp(4);
            target_weights_pct.insert(sym, normalized);
        }

        let initial_cap = a.total_krw.max(dec!(10_000_000));
        let cfg = BacktestConfig {
            initial_capital_krw: initial_cap,
            monthly_contribution_krw: self.backtest_monthly_dca_krw,
            target_weights_pct,
            schedule: self.backtest_schedule,
            fee_bps: dec!(10),
            risk_free_rate_pct: dec!(3.5),
        };

        let Some(result) = run_backtest(&cfg, &bars_map) else {
            self.set_status(
                true,
                "종목 간 공통 거래일 일봉(2일 이상)이 부족합니다. [전 종목 일봉 동기화]를 눌러주세요.",
                cx,
            );
            return;
        };

        let summary_msg = format!(
            "백테스트 완료 ({}거래일 · CAGR {}% · Sharpe {} · MDD -{}%)",
            result.trading_days, result.cagr_pct, result.sharpe_ratio, result.max_drawdown_pct
        );
        self.latest_backtest = Some(result.clone());
        if let Ok(store) = Storage::open(&self.config.storage.db_path) {
            if store.save_backtest_run(&result).is_ok() {
                if let Ok(runs) = store.list_backtest_runs(10) {
                    self.backtest_history = runs;
                }
            }
        }
        self.set_status(false, summary_msg, cx);
    }

    pub fn select_backtest_history(&mut self, idx: usize, cx: &mut Context<Self>) {
        if let Some((_, _, run)) = self.backtest_history.get(idx) {
            self.latest_backtest = Some(run.clone());
            cx.notify();
        }
    }

    pub fn set_watchlist_add_track(&mut self, track: Track, cx: &mut Context<Self>) {
        self.watchlist_add_track = track;
        cx.notify();
    }

    pub fn add_watchlist_item(&mut self, cx: &mut Context<Self>) {
        let symbol = self
            .watchlist_add_symbol_input
            .read(cx)
            .text()
            .trim()
            .to_uppercase();
        if symbol.is_empty() {
            self.set_status(true, "추가할 종목 티커를 입력하세요.", cx);
            return;
        }
        let name_raw = self
            .watchlist_add_name_input
            .read(cx)
            .text()
            .trim()
            .to_string();
        let name = if name_raw.is_empty() {
            symbol.clone()
        } else {
            name_raw
        };

        let item = WatchlistItem {
            symbol: symbol.clone(),
            name,
            track: self.watchlist_add_track,
            note: None,
            added_at: Utc::now(),
        };

        match Storage::open(&self.config.storage.db_path) {
            Ok(store) => match store.upsert_watchlist_item(&item) {
                Ok(()) => {
                    if let Ok(wl) = store.list_watchlist_items() {
                        self.watchlist = wl;
                    }
                    self.watchlist_add_symbol_input
                        .update(cx, |input, cx| input.set_text("", cx));
                    self.watchlist_add_name_input
                        .update(cx, |input, cx| input.set_text("", cx));
                    self.set_status(false, format!("관심 종목 '{symbol}' 을(를) 추가했습니다."), cx);
                }
                Err(e) => self.set_status(true, format!("관심 종목 추가 실패: {e}"), cx),
            },
            Err(e) => self.set_status(true, format!("DB 오류: {e}"), cx),
        }
    }

    pub fn remove_watchlist_item(&mut self, symbol: String, cx: &mut Context<Self>) {
        match Storage::open(&self.config.storage.db_path) {
            Ok(store) => match store.remove_watchlist_item(&symbol) {
                Ok(true) => {
                    if let Ok(wl) = store.list_watchlist_items() {
                        self.watchlist = wl;
                    }
                    self.set_status(false, format!("관심 종목 '{symbol}' 을(를) 삭제했습니다."), cx);
                }
                Ok(false) => self.set_status(true, format!("'{symbol}' 을(를) 찾을 수 없습니다."), cx),
                Err(e) => self.set_status(true, format!("관심 종목 삭제 실패: {e}"), cx),
            },
            Err(e) => self.set_status(true, format!("DB 오류: {e}"), cx),
        }
    }

    pub fn fetch_claude_models(&mut self, cx: &mut Context<Self>) {
        if self.is_loading_models {
            return;
        }
        let claude_cfg = self.config.claude.clone();
        if let Err(e) = claude_cfg.require_api_key() {
            self.set_status(true, format!("{e} — Claude API 키를 먼저 입력하세요."), cx);
            return;
        }
        self.is_loading_models = true;
        cx.notify();

        let (tx, rx) = async_channel::bounded::<Result<Vec<ClaudeModelInfo>, String>>(1);
        self.bridge.spawn(async move {
            let res = match ClaudeClient::new(claude_cfg) {
                Ok(client) => client.list_models().await.map_err(|e| e.to_string()),
                Err(e) => Err(e.to_string()),
            };
            let _ = tx.send(res).await;
        });

        cx.spawn(async move |this, cx| {
            if let Ok(res) = rx.recv().await {
                let _ = this.update(cx, |app, cx| {
                    app.is_loading_models = false;
                    match res {
                        Ok(models) if !models.is_empty() => {
                            app.available_models = models;
                            cx.notify();
                        }
                        Ok(_) => {
                            app.set_status(
                                true,
                                "조회된 Claude 모델이 없어 기본 목록을 유지합니다.",
                                cx,
                            );
                        }
                        Err(err) => {
                            app.set_status(true, format!("모델 목록 조회 실패: {err}"), cx);
                        }
                    }
                });
            }
        })
        .detach();
    }

    pub fn fetch_gpt_models(&mut self, cx: &mut Context<Self>) {
        if self.is_loading_gpt_models {
            return;
        }
        let openai_cfg = self.config.openai.clone();
        if let Err(e) = openai_cfg.require_api_key() {
            self.set_status(
                true,
                format!("{e} — OpenAI GPT API 키를 먼저 입력하세요."),
                cx,
            );
            return;
        }
        self.is_loading_gpt_models = true;
        cx.notify();

        let (tx, rx) = async_channel::bounded::<Result<Vec<ClaudeModelInfo>, String>>(1);
        self.bridge.spawn(async move {
            let res = match OpenAiSubagentClient::new(openai_cfg) {
                Ok(client) => client.list_gpt_models().await.map_err(|e| e.to_string()),
                Err(e) => Err(e.to_string()),
            };
            let _ = tx.send(res).await;
        });

        cx.spawn(async move |this, cx| {
            if let Ok(res) = rx.recv().await {
                let _ = this.update(cx, |app, cx| {
                    app.is_loading_gpt_models = false;
                    match res {
                        Ok(models) if !models.is_empty() => {
                            app.available_gpt_models = models;
                            cx.notify();
                        }
                        Ok(_) => {
                            app.set_status(
                                true,
                                "조회된 GPT 모델이 없어 기본 목록을 유지합니다.",
                                cx,
                            );
                        }
                        Err(err) => {
                            app.set_status(true, format!("GPT 모델 목록 조회 실패: {err}"), cx);
                        }
                    }
                });
            }
        })
        .detach();
    }

    pub fn apply_agent_preset(&mut self, preset: AgentPreset, cx: &mut Context<Self>) {
        self.agent_policy = AgentRoutingPolicy::from_preset_with_catalogs(
            preset,
            &self.available_models,
            &self.available_gpt_models,
        );
        match Storage::open(&self.config.storage.db_path) {
            Ok(store) => {
                let _ = store.save_agent_routing_policy(&self.agent_policy);
            }
            Err(e) => warn!("에이전트 프리셋 저장 실패: {e}"),
        }
        self.set_status(
            false,
            format!("프리셋 '{}' 을(를) 적용했습니다.", preset.label_ko()),
            cx,
        );
    }

    /// Combined deduplicated pool of Anthropic Claude + OpenAI GPT models selectable
    /// for the pre-analysis subagent (`ClassifierSummarizer`).
    pub fn subagent_model_pool(&self) -> Vec<ClaudeModelInfo> {
        let mut seen = HashSet::new();
        let mut combined = Vec::with_capacity(
            self.available_models.len() + self.available_gpt_models.len(),
        );
        for m in self
            .available_models
            .iter()
            .chain(self.available_gpt_models.iter())
        {
            if seen.insert(m.id.clone()) {
                combined.push(m.clone());
            }
        }
        combined
    }

    #[allow(dead_code)]
    pub fn cycle_agent_model(&mut self, role: AgentRole, cx: &mut Context<Self>) {
        let pool: Vec<ClaudeModelInfo> = if role.is_subagent() {
            self.subagent_model_pool()
        } else {
            self.available_models.clone()
        };
        if pool.is_empty() {
            return;
        }
        let current = self.agent_policy.profile_for(role).model_id;
        let next_idx = pool
            .iter()
            .position(|m| m.id == current)
            .map(|i| (i + 1) % pool.len())
            .unwrap_or(0);
        let next_id = pool[next_idx].id.clone();
        if let Err(err) = self.agent_policy.try_set_profile_model(role, next_id) {
            self.set_status(true, err, cx);
            return;
        }
        cx.notify();
    }

    #[allow(dead_code)]
    pub fn cycle_agent_effort(&mut self, role: AgentRole, cx: &mut Context<Self>) {
        self.agent_policy.cycle_profile_effort(role);
        cx.notify();
    }

    pub fn set_agent_model(
        &mut self,
        role: AgentRole,
        model_id: String,
        cx: &mut Context<Self>,
    ) {
        if let Err(err) = self.agent_policy.try_set_profile_model(role, model_id.clone()) {
            self.set_status(true, err, cx);
            return;
        }
        if let Ok(store) = Storage::open(&self.config.storage.db_path) {
            let _ = store.save_agent_routing_policy(&self.agent_policy);
        }
        self.set_status(
            false,
            format!("{} 모델 → {}", role.label_ko(), model_id),
            cx,
        );
    }

    pub fn set_agent_effort(
        &mut self,
        role: AgentRole,
        effort: EffortLevel,
        cx: &mut Context<Self>,
    ) {
        self.agent_policy.set_profile_effort(role, effort);
        if let Ok(store) = Storage::open(&self.config.storage.db_path) {
            let _ = store.save_agent_routing_policy(&self.agent_policy);
        }
        self.set_status(
            false,
            format!("{} 추론 강도 → {}", role.label_ko(), effort.as_str()),
            cx,
        );
    }

    pub fn seed_chart_slots_from_analytics(&mut self) {
        let Some(a) = &self.analytics else {
            return;
        };
        let symbols: Vec<String> = a.holdings.iter().map(|h| h.symbol.clone()).collect();
        if symbols.is_empty() {
            return;
        }
        if self.selected_symbol.is_none() {
            self.selected_symbol = Some(symbols[0].clone());
        }
        for (i, slot) in self.chart_slots.iter_mut().enumerate() {
            if slot.is_none() {
                if let Some(sym) = symbols.get(i % symbols.len()) {
                    *slot = Some(sym.clone());
                }
            }
        }
    }

    pub fn is_symbol_loading(&self, symbol: &str) -> bool {
        self.loading_symbols.contains(symbol)
    }

    pub fn open_symbol_in_charts(&mut self, symbol: String, cx: &mut Context<Self>) {
        self.navigate_to(ActivePage::Charts, cx);
        self.assign_symbol_to_active_slot(symbol, cx);
    }

    pub fn assign_symbol_to_active_slot(&mut self, symbol: String, cx: &mut Context<Self>) {
        let slot_idx = self.active_chart_slot.min(3);
        self.chart_slots[slot_idx] = Some(symbol.clone());
        self.selected_symbol = Some(symbol.clone());
        cx.notify();
        if !self.candles_cache.contains_key(&symbol) {
            self.fetch_candles_for_symbol(symbol, false, cx);
        }
    }

    pub fn set_chart_arrangement(&mut self, arr: Arrangement, cx: &mut Context<Self>) {
        self.chart_arrangement = arr;
        let needed = arr.cells().min(4);
        if self.active_chart_slot >= needed {
            self.active_chart_slot = 0;
        }
        self.seed_chart_slots_from_analytics();
        let to_fetch: Vec<String> = self.chart_slots[..needed]
            .iter()
            .flatten()
            .filter(|sym| !self.candles_cache.contains_key(*sym) && !self.loading_symbols.contains(*sym))
            .cloned()
            .collect();
        cx.notify();
        for sym in to_fetch {
            self.fetch_candles_for_symbol(sym, false, cx);
        }
    }

    pub fn ask_advisor_about_symbol(&mut self, symbol: &str, cx: &mut Context<Self>) {
        let mut prompt = format!("[{symbol} 종목 분석 질문]\n");
        if let Some(a) = &self.analytics {
            if let Some(h) = a.holdings.iter().find(|h| h.symbol.eq_ignore_ascii_case(symbol)) {
                let price_str = match h.currency {
                    Currency::Krw => fmt_krw(h.last_price),
                    Currency::Usd => fmt_usd(h.last_price),
                };
                prompt.push_str(&format!(
                    "- 현재 보유: {} ({}), 수량 {}, 현재가 {}, 평가손익 {}, 수익률 {}, 비중 {:.1}%\n",
                    h.name,
                    h.track.label(),
                    h.quantity,
                    price_str,
                    fmt_krw(h.profit_loss_krw),
                    fmt_signed_pct(h.profit_loss_rate_pct),
                    h.portfolio_weight_pct
                ));
            }
        }
        if let Some(raw) = self.candles_cache.get(symbol) {
            let (_, ohlc) = convert_to_ely_candles(raw);
            if let Some(tech) = compute_technicals(symbol, &ohlc) {
                prompt.push_str(&format!(
                    "- 정량 지표({}봉): 종가 {}, MA20 {}, MA60 {}, RSI(14) {}, 20일 변동성 {}%, 고점 대비 낙폭 {}%\n",
                    tech.bars_count,
                    tech.last_close,
                    tech.ma20.map_or_else(|| "-".into(), |v| v.to_string()),
                    tech.ma60.map_or_else(|| "-".into(), |v| v.to_string()),
                    tech.rsi14.map_or_else(|| "-".into(), |v| v.to_string()),
                    tech.volatility_20d_pct.map_or_else(|| "-".into(), |v| v.to_string()),
                    tech.drawdown_from_high_pct,
                ));
            }
        }
        prompt.push_str("위 정량 지표와 현재 2-Track IPS 관점에서 이 종목의 추세·리스크·적립/비중 조절 의견을 알려주세요.");
        self.ui_prefs.side_panel_open = true;
        self.side_panel_expanded = false;
        self.pin_context_chip(ContextChip::Symbol(symbol.to_string()), cx);
        let key = self.current_thread_key();
        self.advisor_drafts.insert(key, prompt.clone());
        self.advisor_input
            .update(cx, |input, cx| input.set_text(prompt, cx));
        self.save_ui_preferences();
        cx.notify();
    }

    #[allow(dead_code)]
    pub fn select_holding(&mut self, symbol: String, cx: &mut Context<Self>) {
        let already_cached = self.candles_cache.contains_key(&symbol);
        self.selected_symbol = Some(symbol.clone());
        let slot_idx = self.active_chart_slot.min(3);
        self.chart_slots[slot_idx] = Some(symbol.clone());
        cx.notify();
        if !already_cached {
            self.fetch_candles_for_symbol(symbol, false, cx);
        }
    }

    pub fn fetch_candles_for_symbol(
        &mut self,
        symbol: String,
        force: bool,
        cx: &mut Context<Self>,
    ) {
        if self.loading_symbols.contains(&symbol) {
            return;
        }
        if !force && self.candles_cache.contains_key(&symbol) {
            return;
        }
        self.loading_symbols.insert(symbol.clone());
        self.is_loading_candles = true;
        cx.notify();

        let source = self.data_source;
        let toss_cfg = self.config.toss.clone();
        let sym = symbol.clone();

        enum CandleMsg {
            Progress(ProgressSnapshot),
            Done(Result<(String, Vec<CandleDto>), String>),
        }

        let (tx, rx) = async_channel::unbounded::<CandleMsg>();
        let (tx_prog, rx_prog) = async_channel::unbounded::<ProgressSnapshot>();

        let tx_fwd = tx.clone();
        self.bridge.spawn(async move {
            while let Ok(snap) = rx_prog.recv().await {
                if tx_fwd.send(CandleMsg::Progress(snap)).await.is_err() {
                    break;
                }
            }
        });

        self.bridge.spawn(async move {
            let hook: Arc<dyn ProgressHook> = Arc::new(ChannelProgressHook(tx_prog));
            let mut tracker = ProcessTracker::new(
                PipelineKind::PortfolioSync,
                format!("{} 일봉 캔들 조회", sym),
                &[
                    ("fetch", "토스증권 일봉 조회"),
                    ("render", "차트·기술지표 계산"),
                ],
                hook,
            );

            tracker.start_stage(0, Some(sym.clone()));
            let provider: Result<Arc<dyn TossDataProvider>, String> = match source {
                DataSource::Mock => Ok(Arc::new(MockTossClient::new(toss_cfg.default_usd_krw_rate))),
                DataSource::Live => LiveTossClient::new(toss_cfg)
                    .map(|c| Arc::new(c) as Arc<dyn TossDataProvider>)
                    .map_err(|e| e.to_string()),
            };

            let outcome = match provider {
                Ok(p) => match p.get_candles(&sym, 180).await {
                    Ok(candles) => {
                        tracker.complete_stage(0, Some(format!("{}봉", candles.len())));
                        tracker.start_stage(1, None);
                        tracker.complete_stage(1, None);
                        tracker.finish(Some(format!("{} 차트 준비 완료", sym)));
                        Ok((sym, candles))
                    }
                    Err(e) => {
                        tracker.fail_stage(0, e.to_string());
                        Err(e.to_string())
                    }
                },
                Err(e) => {
                    tracker.fail_stage(0, e.clone());
                    Err(e)
                }
            };
            let _ = tx.send(CandleMsg::Done(outcome)).await;
        });

        let sym_for_cleanup = symbol;
        cx.spawn(async move |this, cx| {
            while let Ok(msg) = rx.recv().await {
                match msg {
                    CandleMsg::Progress(p) => {
                        let _ = this.update(cx, |app, cx| {
                            app.set_progress(p, cx);
                        });
                    }
                    CandleMsg::Done(res) => {
                        let _ = this.update(cx, |app, cx| {
                            app.loading_symbols.remove(&sym_for_cleanup);
                            app.is_loading_candles = !app.loading_symbols.is_empty();
                            match res {
                                Ok((sym, candles)) => {
                                    let count = candles.len();
                                    app.candles_cache.insert(sym.clone(), candles);
                                    app.recompute_core_engines();
                                    app.set_status(
                                        false,
                                        format!("{} 일봉 {}개를 불러왔습니다.", sym, count),
                                        cx,
                                    );
                                }
                                Err(err) => {
                                    app.set_status(
                                        true,
                                        format!("차트 데이터 조회 실패: {err}"),
                                        cx,
                                    );
                                }
                            }
                        });
                        break;
                    }
                }
            }
        })
        .detach();
    }

    pub fn save_agent_policy(&mut self, cx: &mut Context<Self>) {
        match Storage::open(&self.config.storage.db_path) {
            Ok(store) => match store.save_agent_routing_policy(&self.agent_policy) {
                Ok(()) => self.set_status(false, "Claude 멀티 에이전트 구성을 저장했습니다.", cx),
                Err(e) => self.set_status(true, format!("에이전트 구성 저장 실패: {e}"), cx),
            },
            Err(e) => self.set_status(true, format!("DB 오류: {e}"), cx),
        }
    }

    pub fn active_context_labels(&self) -> Vec<String> {
        let mut labels = Vec::new();
        if !self.mute_active_view_chip {
            labels.push(format!("화면: {}", self.active_page.label_ko()));
            if self.active_page == ActivePage::Charts {
                if let Some(sym) = self.active_chart_symbol() {
                    if !self
                        .pinned_context_chips
                        .iter()
                        .any(|c| matches!(c, ContextChip::Symbol(s) if s.eq_ignore_ascii_case(&sym)))
                    {
                        labels.push(format!("차트: {sym}"));
                    }
                }
            }
        }
        for chip in &self.pinned_context_chips {
            labels.push(chip.label());
        }
        labels
    }

    pub fn submit_advisor_input(&mut self, raw: String, cx: &mut Context<Self>) {
        let trimmed = raw.trim().to_string();
        if trimmed.is_empty() {
            return;
        }
        self.context_picker_open = false;

        if let Some(cmd) = parse_slash_command(&trimmed) {
            match cmd {
                ParsedSlashCommand::RunStrategy(horizon) => {
                    let key = self.current_thread_key();
                    self.advisor_threads.entry(key).or_default().push(ChatMessage {
                        role: "assistant".to_string(),
                        content: format!(
                            "`/{}` 명령을 실행했습니다. **{} 전략 파이프라인** 진행 상황은 좌측 `AGENT TASKS`와 [투자 전략] 화면에서 확인할 수 있습니다.",
                            horizon.as_str(),
                            horizon.label_ko()
                        ),
                        mode: SidePanelMode::Task,
                        context_labels: Vec::new(),
                        proposals: Vec::new(),
                    });
                    self.persist_advisor_thread(key);
                    self.run_strategy_analysis(horizon, cx);
                    return;
                }
                ParsedSlashCommand::ClearThread => {
                    self.clear_current_thread(cx);
                    return;
                }
                ParsedSlashCommand::RebalanceTask(extra) => {
                    self.pin_context_chip(ContextChip::RebalancePlan, cx);
                    self.pin_context_chip(ContextChip::IpsPolicy, cx);
                    self.side_panel_mode = SidePanelMode::Task;
                    let q = if extra.is_empty() {
                        "현재 Cash-First 리밸런싱 시뮬레이션과 IPS 목표 비중 괴리를 기준으로 실행 우선순위와 매수/점검 체크리스트를 작성해주세요.".to_string()
                    } else {
                        format!("리밸런싱 요청({extra}): 현재 Cash-First 리밸런싱 및 IPS 기준으로 실행 체크리스트를 작성해주세요.")
                    };
                    self.send_advisor_question(q, cx);
                    return;
                }
                ParsedSlashCommand::CheckFxTask => {
                    self.pin_context_chip(ContextChip::IpsPolicy, cx);
                    self.side_panel_mode = SidePanelMode::Task;
                    let q = "현재 포트폴리오의 실질 통화 노출(원화/환헤지 H vs 달러 환노출 UH/직접투자)과 USD/KRW 기준선, 국내상장 해외ETF 중복 리스크를 점검하고 실행 체크리스트를 제안해주세요.".to_string();
                    self.send_advisor_question(q, cx);
                    return;
                }
                ParsedSlashCommand::CompareTask(args) => {
                    let known: Vec<String> = self
                        .known_symbol_candidates()
                        .into_iter()
                        .map(|(s, _)| s)
                        .collect();
                    for sym in &args {
                        let resolved = known
                            .iter()
                            .find(|k| k.eq_ignore_ascii_case(sym))
                            .cloned()
                            .unwrap_or_else(|| sym.clone());
                        self.pin_context_chip(ContextChip::Symbol(resolved), cx);
                    }
                    self.side_panel_mode = SidePanelMode::Task;
                    let pinned_syms: Vec<String> = self
                        .pinned_context_chips
                        .iter()
                        .filter_map(|c| match c {
                            ContextChip::Symbol(s) => Some(s.clone()),
                            _ => None,
                        })
                        .collect();
                    let target_desc = if pinned_syms.is_empty() {
                        "보유 상위 종목들".to_string()
                    } else {
                        pinned_syms.join(", ")
                    };
                    let q = format!(
                        "[{target_desc}] 간 Track A/B 역할, 환노출, 수익률·리스크 지표(변동성/RSI/상관계수), 비중 조절 방향을 비교 분석해주세요."
                    );
                    self.send_advisor_question(q, cx);
                    return;
                }
            }
        }

        let known_syms: Vec<String> = self
            .known_symbol_candidates()
            .into_iter()
            .map(|(s, _)| s)
            .collect();
        for chip in extract_inline_mentions(&trimmed, &known_syms) {
            self.pin_context_chip(chip, cx);
        }
        self.send_advisor_question(trimmed, cx);
    }

    pub fn set_inline_proposal_status(
        &mut self,
        thread_key: ThreadKey,
        msg_idx: usize,
        proposal_id: Uuid,
        status: ActionStatus,
        cx: &mut Context<Self>,
    ) {
        if let Some(msgs) = self.advisor_threads.get_mut(&thread_key) {
            if let Some(msg) = msgs.get_mut(msg_idx) {
                if let Some(prop) = msg.proposals.iter_mut().find(|p| p.id == proposal_id) {
                    prop.status = status;
                }
            }
        }
        self.persist_advisor_thread(thread_key);
        cx.notify();
    }

    pub fn save_inline_proposal_to_checklist(
        &mut self,
        thread_key: ThreadKey,
        msg_idx: usize,
        proposal_id: Uuid,
        cx: &mut Context<Self>,
    ) {
        let action_opt = self
            .advisor_threads
            .get(&thread_key)
            .and_then(|msgs| msgs.get(msg_idx))
            .and_then(|msg| msg.proposals.iter().find(|p| p.id == proposal_id))
            .map(|p| p.to_strategy_action(StrategyHorizon::Daily));

        let Some(action) = action_opt else {
            return;
        };

        match Storage::open(&self.config.storage.db_path) {
            Ok(mut store) => match store.save_standalone_action(&action) {
                Ok(()) => {
                    if let Some(msgs) = self.advisor_threads.get_mut(&thread_key) {
                        if let Some(msg) = msgs.get_mut(msg_idx) {
                            if let Some(prop) = msg.proposals.iter_mut().find(|p| p.id == proposal_id) {
                                prop.saved_to_checklist = true;
                            }
                        }
                    }
                    if let Ok(acts) = store.list_actions(None, 40) {
                        self.actions = acts;
                    }
                    self.persist_advisor_thread(thread_key);
                    self.set_status(false, "체크리스트에 액션을 저장했습니다.", cx);
                }
                Err(e) => self.set_status(true, format!("체크리스트 저장 실패: {e}"), cx),
            },
            Err(e) => self.set_status(true, format!("DB 오류: {e}"), cx),
        }
    }

    pub fn send_advisor_question(&mut self, question: String, cx: &mut Context<Self>) {
        if self.is_chatting {
            return;
        }
        let claude_cfg = self.config.claude.clone();
        if let Err(e) = claude_cfg.require_api_key() {
            self.set_status(
                true,
                format!("{e} — 설정 화면에서 오늘의 Claude API 키를 입력하세요."),
                cx,
            );
            return;
        }

        let target_key = self.current_thread_key();
        let run_mode = self.side_panel_mode;
        let ctx_labels = self.active_context_labels();
        self.active_chat_thread = Some(target_key);
        self.advisor_threads
            .entry(target_key)
            .or_default()
            .push(ChatMessage {
                role: "user".to_string(),
                content: question.clone(),
                mode: run_mode,
                context_labels: ctx_labels,
                proposals: Vec::new(),
            });
        self.advisor_drafts.remove(&target_key);
        self.persist_advisor_thread(target_key);
        self.is_chatting = true;
        self.advisor_streaming.clear();
        cx.notify();

        let system_ctx = self.build_advisor_system_context();
        let history: Vec<(String, String)> = self
            .advisor_threads
            .get(&target_key)
            .map(|msgs| {
                msgs.iter()
                    .map(|m| (m.role.clone(), m.content.clone()))
                    .collect()
            })
            .unwrap_or_default();
        let profile = self.agent_policy.profile_for(AgentRole::AdvisorChat);

        enum ChatMsg {
            Progress(ProgressSnapshot),
            Meta {
                pipeline_id: Uuid,
                model_id: String,
                summary: String,
            },
            Chunk(String),
            Done {
                pipeline_id: Uuid,
                result: Result<(String, u64, u64), String>,
            },
        }

        let (tx, rx) = async_channel::unbounded::<ChatMsg>();
        let (tx_prog, rx_prog) = async_channel::unbounded::<ProgressSnapshot>();
        let tx_fwd = tx.clone();
        self.bridge.spawn(async move {
            while let Ok(snap) = rx_prog.recv().await {
                if tx_fwd.send(ChatMsg::Progress(snap)).await.is_err() {
                    break;
                }
            }
        });

        let question_summary: String = question.chars().take(80).collect();
        self.bridge.spawn(async move {
            let hook: Arc<dyn ProgressHook> = Arc::new(ChannelProgressHook(tx_prog));
            let mut tracker = ProcessTracker::new(
                PipelineKind::AdvisorChat,
                "AI 어드바이저 질의응답",
                &[
                    ("context", "2-Track 컨텍스트 구성"),
                    ("stream", "Claude 어드바이저 응답"),
                ],
                hook,
            );
            let pipeline_id = tracker.pipeline_id();
            let _ = tx
                .send(ChatMsg::Meta {
                    pipeline_id,
                    model_id: profile.model_id.clone(),
                    summary: question_summary,
                })
                .await;

            tracker.start_stage(0, None);
            tracker.complete_stage(0, None);
            tracker.start_stage(1, Some(profile.model_id.clone()));

            let outcome = match ClaudeClient::new(claude_cfg) {
                Ok(client) => {
                    let tx_c = tx.clone();
                    let mut chars = 0usize;
                    let mut last_b = 0usize;
                    match client
                        .chat_streaming(&profile, &system_ctx, &history, |chunk| {
                            chars += chunk.len();
                            let b = chars / 200;
                            if b > last_b {
                                last_b = b;
                                tracker.update_stage_progress(
                                    1,
                                    (chars as f32 / 1500.0).min(0.95),
                                    Some(format!("수신 {chars} chars")),
                                );
                            }
                            let _ = tx_c.try_send(ChatMsg::Chunk(chunk.to_string()));
                        })
                        .await
                    {
                        Ok(res) => {
                            tracker.complete_stage(1, Some(format!("tokens {}/{}", res.1, res.2)));
                            tracker.finish(Some("어드바이저 응답 완료".to_string()));
                            Ok(res)
                        }
                        Err(e) => {
                            tracker.fail_stage(1, e.to_string());
                            Err(e.to_string())
                        }
                    }
                }
                Err(e) => {
                    tracker.fail_stage(1, e.to_string());
                    Err(e.to_string())
                }
            };
            let _ = tx
                .send(ChatMsg::Done {
                    pipeline_id,
                    result: outcome,
                })
                .await;
        });

        cx.spawn(async move |this, cx| {
            while let Ok(msg) = rx.recv().await {
                match msg {
                    ChatMsg::Progress(p) => {
                        let _ = this.update(cx, |app, cx| {
                            app.set_progress(p, cx);
                        });
                    }
                    ChatMsg::Meta {
                        pipeline_id,
                        model_id,
                        summary,
                    } => {
                        let _ = this.update(cx, |app, cx| {
                            if let Some(task) = app.agent_tasks.iter_mut().find(|t| t.id == pipeline_id) {
                                task.model_used = Some(model_id);
                                task.summary = Some(summary);
                                cx.notify();
                            }
                        });
                    }
                    ChatMsg::Chunk(c) => {
                        let _ = this.update(cx, |app, cx| {
                            app.advisor_streaming.push_str(&c);
                            cx.notify();
                        });
                    }
                    ChatMsg::Done {
                        pipeline_id,
                        result: res,
                    } => {
                        let _ = this.update(cx, |app, cx| {
                            app.is_chatting = false;
                            app.active_chat_thread = None;
                            match res {
                                Ok((reply, in_tok, out_tok)) => {
                                    if let Some(task) =
                                        app.agent_tasks.iter_mut().find(|t| t.id == pipeline_id)
                                    {
                                        task.input_tokens = in_tok;
                                        task.output_tokens = out_tok;
                                    }
                                    app.persist_agent_task_by_id(pipeline_id);
                                    app.advisor_streaming.clear();
                                    let (content, proposals) = if run_mode == SidePanelMode::Task {
                                        parse_inline_action_proposals(&reply)
                                    } else {
                                        (reply, Vec::new())
                                    };
                                    app.advisor_threads
                                        .entry(target_key)
                                        .or_default()
                                        .push(ChatMessage {
                                            role: "assistant".to_string(),
                                            content,
                                            mode: run_mode,
                                            context_labels: Vec::new(),
                                            proposals,
                                        });
                                    app.persist_advisor_thread(target_key);
                                    app.set_status(
                                        false,
                                        format!("어드바이저 응답 완료 (tokens {in_tok}/{out_tok})"),
                                        cx,
                                    );
                                }
                                Err(err) => {
                                    app.persist_agent_task_by_id(pipeline_id);
                                    app.advisor_streaming.clear();
                                    app.set_status(true, format!("어드바이저 오류: {err}"), cx);
                                }
                            }
                        });
                        break;
                    }
                }
            }
        })
        .detach();
    }

    pub fn active_chart_symbol(&self) -> Option<String> {
        if self.active_page == ActivePage::Charts {
            let slot_idx = self.active_chart_slot.min(3);
            return self.chart_slots[slot_idx]
                .clone()
                .or_else(|| self.selected_symbol.clone());
        }
        None
    }

    pub fn active_context_symbol(&self) -> Option<String> {
        if let Some(sym) = self.pinned_context_chips.iter().find_map(|c| match c {
            ContextChip::Symbol(s) => Some(s.clone()),
            _ => None,
        }) {
            return Some(sym);
        }
        if !self.mute_active_view_chip {
            return self.active_chart_symbol();
        }
        None
    }

    fn build_advisor_system_context(&self) -> String {
        let active_reports: Vec<StrategyReport> = [
            StrategyHorizon::Quarterly,
            StrategyHorizon::Monthly,
            StrategyHorizon::Weekly,
            StrategyHorizon::Daily,
        ]
        .into_iter()
        .filter_map(|h| self.reports_by_horizon.get(&h).cloned())
        .collect();

        let mut prompt = build_advisor_system_prompt(
            self.analytics.as_ref(),
            &self.ips,
            self.quant_report.as_ref(),
            self.rebalance_plan.as_ref(),
            &active_reports,
            self.latest_backtest.as_ref(),
        );

        let mut ui_ctx = format!(
            "\n\n[현재 UI 워크스페이스 컨텍스트]\n- 대화 스레드 범위: {}\n- 실행 모드: {}",
            self.ui_prefs.side_panel_scope.label_ko(),
            self.side_panel_mode.label_ko(),
        );
        if !self.mute_active_view_chip {
            ui_ctx.push_str(&format!("\n- 현재 활성 화면: {}", self.active_page.label_ko()));
            if let Some(sym) = self.active_chart_symbol() {
                ui_ctx.push_str(&format!("\n- 차트 활성 종목: {sym}"));
            }
        }

        if !self.pinned_context_chips.is_empty() {
            ui_ctx.push_str("\n- 사용자가 명시적으로 고정한 컨텍스트 칩:");
            for chip in &self.pinned_context_chips {
                match chip {
                    ContextChip::Symbol(sym) => {
                        ui_ctx.push_str(&format!("\n  * [종목 {sym}]"));
                        if let Some(a) = &self.analytics {
                            if let Some(h) = a.holdings.iter().find(|h| h.symbol.eq_ignore_ascii_case(sym)) {
                                ui_ctx.push_str(&format!(
                                    " 보유={}주, 평가={}, 수익률={}, 비중={:.1}%",
                                    h.quantity,
                                    fmt_krw(h.evaluation_krw),
                                    fmt_signed_pct(h.profit_loss_rate_pct),
                                    h.portfolio_weight_pct
                                ));
                            }
                        }
                        if let Some(raw) = self.candles_cache.get(sym) {
                            let (_, ohlc) = convert_to_ely_candles(raw);
                            if let Some(tech) = compute_technicals(sym, &ohlc) {
                                ui_ctx.push_str(&format!(
                                    " | MA20={}, MA60={}, RSI14={}, 변동성={}%, 고점낙폭={}%",
                                    tech.ma20.map_or_else(|| "-".into(), |v| v.to_string()),
                                    tech.ma60.map_or_else(|| "-".into(), |v| v.to_string()),
                                    tech.rsi14.map_or_else(|| "-".into(), |v| v.to_string()),
                                    tech.volatility_20d_pct.map_or_else(|| "-".into(), |v| v.to_string()),
                                    tech.drawdown_from_high_pct
                                ));
                            }
                        }
                    }
                    ContextChip::IpsPolicy => {
                        ui_ctx.push_str("\n  * [IPS 투자정책] 목표 비중, 환율 기준선, 단일종목·현금 한도를 최우선 기준으로 검증하십시오.");
                    }
                    ContextChip::RebalancePlan => {
                        ui_ctx.push_str("\n  * [Cash-First 리밸런싱] 현재 시뮬레이션된 배분/괴리율 수치를 중심으로 실행 순서를 제시하십시오.");
                    }
                    ContextChip::QuantRisk => {
                        ui_ctx.push_str("\n  * [퀀트 리스크] VaR, CVaR, HHI 집중도, 고상관 종목 쌍(>=0.85)을 집중 진단하십시오.");
                    }
                    ContextChip::Memory => {
                        ui_ctx.push_str("\n  * [투자 메모리] 사용자가 기록한 투자 원칙·종목 논리·매매 복기를 최우선 기준으로 준수하십시오.");
                    }
                    ContextChip::StrategyHorizon(h) => {
                        ui_ctx.push_str(&format!("\n  * [{} 전략 리포트] 해당 주기 리포트와의 정합성을 우선 점검하십시오.", h.label_ko()));
                    }
                }
            }
        }

        if let Some(mem_block) = self.build_enabled_memories_prompt_block() {
            ui_ctx.push_str(&format!("\n\n{mem_block}"));
        }

        if self.side_panel_mode == SidePanelMode::Task {
            ui_ctx.push_str(
                "\n\n[Task 모드 출력 지침]\n\
                실행 가능한 Read-Only 참고 액션(매수/매도/리밸런싱/환전/관심점검)이 도출되면, 한국어 설명 맨 마지막에 선택적으로 아래와 같은 ```pbai-actions``` JSON 배열 블록을 추가하십시오:\n\
                ```pbai-actions\n\
                [\n  {\n    \"track\": \"krw_track\" | \"usd_direct_track\" | null,\n    \"symbol\": \"티커 또는 null\",\n    \"action_kind\": \"buy\" | \"sell\" | \"rebalance\" | \"hold\" | \"fx_convert\" | \"watch\",\n    \"suggested_amount_krw\": 500000,\n    \"suggested_amount_usd\": null,\n    \"rationale\": \"구체적 근거\",\n    \"priority\": \"high\" | \"medium\" | \"low\"\n  }\n]\n\
                ```",
            );
        }

        prompt.push_str(&ui_ctx);
        prompt
    }
}
