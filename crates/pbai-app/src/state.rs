use std::collections::{HashMap, HashSet};
use std::sync::Arc;

use chrono::Utc;
use ely_gpui_component::finance::{Arrangement, ChartKind, ChartSync};
use ely_gpui_component::forms::{InputEvent, TextInput};
use ely_gpui_component::theme::{ActiveTheme, Density, Mode, Theme};
use gpui::{AppContext, Context, Entity, FocusHandle, Subscription, Window};
use pbai_claude::{AnalysisContext, ClaudeClient, OpenAiSubagentClient};
use pbai_core::{
    compute_analytics, compute_technicals, ActionStatus, AgentPreset, AgentRole,
    AgentRoutingPolicy, AppConfig, AssetClass, AssetClassificationOverride, ClaudeModelInfo,
    Currency, EffortLevel, FxExposure, IpsPolicy, MarketColorMode, PipelineKind,
    PortfolioAnalytics, PortfolioSnapshot, ProcessTracker, ProgressHook, ProgressSnapshot,
    StrategyAction, StrategyHorizon, StrategyReport, ThemePreference, Track, UiDensity,
    UiPreferences,
};
use pbai_storage::{ReportSummary, Storage};
use pbai_toss::{CandleDto, LiveTossClient, MockTossClient, TossDataProvider};
use rust_decimal::Decimal;
use secrecy::SecretString;
use tracing::warn;
use uuid::Uuid;

use crate::chart::convert_to_ely_candles;
use crate::format::{fmt_krw, fmt_signed_pct, fmt_usd};
use crate::runtime::TokioBridge;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ActivePage {
    Dashboard,
    Charts,
    Portfolio,
    Strategy,
    Advisor,
    Settings,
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

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DataSource {
    Live,
    Mock,
}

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
    pub status_message: Option<(bool, String)>,
    pub advisor_messages: Vec<(String, String)>,
    pub advisor_streaming: String,
    pub is_chatting: bool,
    pub claude_key_input: Entity<TextInput>,
    pub openai_key_input: Entity<TextInput>,
    pub advisor_input: Entity<TextInput>,
    pub watchlist_filter_input: Entity<TextInput>,
    pub portfolio_filter_input: Entity<TextInput>,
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
                },
                storage: pbai_core::StorageConfig {
                    db_path: std::path::PathBuf::from("data/pbai.db"),
                },
            }
        });

        let data_source = if config.toss.is_configured() {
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
                .placeholder("sk-... (서브에이전트 전용 OpenAI GPT API 키 입력)")
                .masked()
        });
        let advisor_input = cx.new(|cx| {
            TextInput::new(window, cx)
                .placeholder("현재 2-Track 포트폴리오 및 전략에 대해 질문하세요 (Enter 전송)")
        });
        let watchlist_filter_input = cx.new(|cx| {
            TextInput::new(window, cx).placeholder("종목 코드/이름 필터...")
        });
        let portfolio_filter_input = cx.new(|cx| {
            TextInput::new(window, cx).placeholder("종목 코드/이름 검색...")
        });
        let chart_sync = cx.new(|_| ChartSync::default());

        let sub = cx.subscribe(&advisor_input, |this, input, event: &InputEvent, cx| {
            if *event == InputEvent::Submit {
                let text = input.read(cx).text().trim().to_string();
                if !text.is_empty() && !this.is_chatting {
                    input.update(cx, |state, cx| state.set_text("", cx));
                    this.send_advisor_question(text, cx);
                }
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
            reports_by_horizon: HashMap::new(),
            report_history: Vec::new(),
            actions: Vec::new(),
            active_page: ActivePage::Dashboard,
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
            status_message: None,
            advisor_messages: Vec::new(),
            advisor_streaming: String::new(),
            is_chatting: false,
            claude_key_input,
            openai_key_input,
            advisor_input,
            watchlist_filter_input,
            portfolio_filter_input,
            ui_prefs: UiPreferences::default(),
            _subscriptions: vec![sub, filter_sub, port_filter_sub, appearance_sub],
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

    pub fn load_from_storage(&mut self) {
        match Storage::open(&self.config.storage.db_path) {
            Ok(store) => {
                if let Ok(ips) = store.get_ips_policy() {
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
                if let Ok(snap_opt) = store.latest_snapshot() {
                    if let Some(snap) = snap_opt {
                        let prior = store.snapshot_before(snap.captured_at).ok().flatten();
                        self.analytics =
                            Some(compute_analytics(&snap, &self.ips, prior.as_ref()));
                        self.latest_snapshot = Some(snap);
                    }
                }
                if let Ok(snaps) = store.list_snapshots(60) {
                    self.snapshot_history = snaps;
                }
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
            }
            Err(e) => {
                self.status_message = Some((true, format!("SQLite 로드 실패: {e}")));
            }
        }
    }

    pub fn set_status(&mut self, is_error: bool, msg: impl Into<String>, cx: &mut Context<Self>) {
        self.status_message = Some((is_error, msg.into()));
        cx.notify();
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

    pub fn dismiss_status(&mut self, cx: &mut Context<Self>) {
        self.status_message = None;
        cx.notify();
    }

    pub fn clear_advisor_messages(&mut self, cx: &mut Context<Self>) {
        self.advisor_messages.clear();
        self.advisor_streaming.clear();
        cx.notify();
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
            "nav:dashboard" => {
                self.active_page = ActivePage::Dashboard;
                cx.notify();
            }
            "nav:charts" => {
                self.active_page = ActivePage::Charts;
                cx.notify();
            }
            "nav:portfolio" => {
                self.active_page = ActivePage::Portfolio;
                cx.notify();
            }
            "nav:strategy" => {
                self.active_page = ActivePage::Strategy;
                cx.notify();
            }
            "nav:advisor" => {
                self.active_page = ActivePage::Advisor;
                cx.notify();
            }
            "nav:settings" => {
                self.active_page = ActivePage::Settings;
                cx.notify();
            }
            "act:refresh" => self.refresh_portfolio(cx),
            "act:theme" => self.cycle_theme_preference(window, cx),
            "act:daily" => {
                self.active_page = ActivePage::Strategy;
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
        self.status_message = Some((false, "계좌 스냅샷 조회 중...".to_string()));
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
                let prior = store.snapshot_before(snap.captured_at).ok().flatten();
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
                            app.active_progress = Some(p);
                            cx.notify();
                        });
                    }
                    FetchMsg::Done(res) => {
                        let _ = this.update(cx, |app, cx| {
                            app.is_fetching = false;
                            match res {
                                Ok((snap, analytics)) => {
                                    app.latest_snapshot = Some(snap.clone());
                                    app.snapshot_history.insert(0, snap);
                                    if app.snapshot_history.len() > 60 {
                                        app.snapshot_history.truncate(60);
                                    }
                                    app.analytics = Some(analytics);
                                    app.seed_chart_slots_from_analytics();
                                    app.status_message = Some((
                                        false,
                                        format!(
                                            "{} 계좌 스냅샷을 업데이트했습니다.",
                                            if app.data_source == DataSource::Live {
                                                "실계좌"
                                            } else {
                                                "MOCK"
                                            }
                                        ),
                                    ));
                                }
                                Err(err) => {
                                    app.status_message = Some((true, format!("조회 실패: {err}")));
                                }
                            }
                            cx.notify();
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

        self.selected_horizon = horizon;
        self.is_analyzing = true;
        self.streaming_text.clear();
        self.status_message = Some((
            false,
            format!(
                "전략 파이프라인 실행 중 (메인: {} / 서브에이전트: {})...",
                profile.model_id, subagent_profile.model_id
            ),
        ));
        cx.notify();

        enum StreamMsg {
            Progress(ProgressSnapshot),
            Chunk(String),
            Done(Result<StrategyReport, String>),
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
                    ("subagent", "GPT 서브에이전트 사전 점검"),
                    ("claude", "Claude 메인 전략 스트리밍"),
                    ("save", "SQLite 리포트 저장"),
                ],
                hook,
            );

            tracker.start_stage(0, Some(format!("상위전략 {}건", upper_reports.len())));
            tracker.complete_stage(0, None);

            let subagent_brief = if openai_cfg.is_configured() {
                tracker.start_stage(1, Some(format!("모델: {}", subagent_profile.model_id)));
                match OpenAiSubagentClient::new(openai_cfg) {
                    Ok(sub) => {
                        match sub
                            .run_preanalysis_brief(&subagent_profile, &analytics, &ips, horizon)
                            .await
                        {
                            Ok((brief, in_t, out_t)) => {
                                tracker.complete_stage(1, Some(format!("tokens {in_t}/{out_t}")));
                                Some(brief)
                            }
                            Err(e) => {
                                tracker.skip_stage(1, format!("서브에이전트 생략: {e}"));
                                None
                            }
                        }
                    }
                    Err(e) => {
                        tracker.skip_stage(1, format!("초기화 실패: {e}"));
                        None
                    }
                }
            } else {
                tracker.skip_stage(1, "OPENAI_API_KEY 미설정 (건너뜀)");
                None
            };

            let ctx_payload = AnalysisContext {
                horizon,
                analytics,
                ips,
                upper_reports,
                latest_same_horizon_report: latest_same,
                subagent_brief,
                user_note: None,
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
            let _ = tx.send(StreamMsg::Done(outcome)).await;
        });

        cx.spawn(async move |this, cx| {
            while let Ok(msg) = rx.recv().await {
                match msg {
                    StreamMsg::Progress(p) => {
                        let _ = this.update(cx, |app, cx| {
                            app.active_progress = Some(p);
                            cx.notify();
                        });
                    }
                    StreamMsg::Chunk(chunk) => {
                        let _ = this.update(cx, |app, cx| {
                            app.streaming_text.push_str(&chunk);
                            cx.notify();
                        });
                    }
                    StreamMsg::Done(res) => {
                        let _ = this.update(cx, |app, cx| {
                            app.is_analyzing = false;
                            match res {
                                Ok(report) => {
                                    app.reports_by_horizon.insert(report.horizon, report.clone());
                                    app.load_from_storage();
                                    app.status_message = Some((
                                        false,
                                        format!(
                                            "{} 리포트 생성 완료 (액션 {}건, tokens {}/{})",
                                            report.horizon.label_ko(),
                                            report.actions.len(),
                                            report.input_tokens,
                                            report.output_tokens
                                        ),
                                    ));
                                }
                                Err(err) => {
                                    app.status_message = Some((true, err));
                                }
                            }
                            cx.notify();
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
        self.set_status(false, "Anthropic /v1/models 최신 모델 목록 조회 중...", cx);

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
                            let count = models.len();
                            app.available_models = models;
                            app.status_message = Some((
                                false,
                                format!("최신 Claude 모델 {}건을 불러왔습니다.", count),
                            ));
                        }
                        Ok(_) => {
                            app.status_message =
                                Some((true, "조회된 Claude 모델이 없어 기본 목록을 유지합니다.".to_string()));
                        }
                        Err(err) => {
                            app.status_message = Some((true, format!("모델 목록 조회 실패: {err}")));
                        }
                    }
                    cx.notify();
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
        self.set_status(false, "OpenAI /v1/models GPT 모델 목록 조회 중...", cx);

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
                            let count = models.len();
                            app.available_gpt_models = models;
                            app.status_message = Some((
                                false,
                                format!("최신 GPT 서브에이전트 모델 {}건을 불러왔습니다.", count),
                            ));
                        }
                        Ok(_) => {
                            app.status_message = Some((
                                true,
                                "조회된 GPT 모델이 없어 기본 목록을 유지합니다.".to_string(),
                            ));
                        }
                        Err(err) => {
                            app.status_message =
                                Some((true, format!("GPT 모델 목록 조회 실패: {err}")));
                        }
                    }
                    cx.notify();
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

    #[allow(dead_code)]
    pub fn cycle_agent_model(&mut self, role: AgentRole, cx: &mut Context<Self>) {
        let pool = if role.is_subagent() {
            &self.available_gpt_models
        } else {
            &self.available_models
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
        self.active_page = ActivePage::Charts;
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
        self.advisor_input
            .update(cx, |input, cx| input.set_text(prompt, cx));
        self.active_page = ActivePage::Advisor;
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
                            app.active_progress = Some(p);
                            cx.notify();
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
                                    app.status_message = Some((
                                        false,
                                        format!("{} 일봉 {}개를 불러왔습니다.", sym, count),
                                    ));
                                }
                                Err(err) => {
                                    app.status_message =
                                        Some((true, format!("차트 데이터 조회 실패: {err}")));
                                }
                            }
                            cx.notify();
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

        self.advisor_messages
            .push(("user".to_string(), question.clone()));
        self.is_chatting = true;
        self.advisor_streaming.clear();
        cx.notify();

        let system_ctx = self.build_advisor_system_context();
        let history = self.advisor_messages.clone();
        let profile = self.agent_policy.profile_for(AgentRole::AdvisorChat);

        enum ChatMsg {
            Progress(ProgressSnapshot),
            Chunk(String),
            Done(Result<(String, u64, u64), String>),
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
            let _ = tx.send(ChatMsg::Done(outcome)).await;
        });

        cx.spawn(async move |this, cx| {
            while let Ok(msg) = rx.recv().await {
                match msg {
                    ChatMsg::Progress(p) => {
                        let _ = this.update(cx, |app, cx| {
                            app.active_progress = Some(p);
                            cx.notify();
                        });
                    }
                    ChatMsg::Chunk(c) => {
                        let _ = this.update(cx, |app, cx| {
                            app.advisor_streaming.push_str(&c);
                            cx.notify();
                        });
                    }
                    ChatMsg::Done(res) => {
                        let _ = this.update(cx, |app, cx| {
                            app.is_chatting = false;
                            match res {
                                Ok((reply, in_tok, out_tok)) => {
                                    app.advisor_streaming.clear();
                                    app.advisor_messages.push(("assistant".to_string(), reply));
                                    app.status_message = Some((
                                        false,
                                        format!("어드바이저 응답 완료 (tokens {in_tok}/{out_tok})"),
                                    ));
                                }
                                Err(err) => {
                                    app.advisor_streaming.clear();
                                    app.status_message =
                                        Some((true, format!("어드바이저 오류: {err}")));
                                }
                            }
                            cx.notify();
                        });
                        break;
                    }
                }
            }
        })
        .detach();
    }

    fn build_advisor_system_context(&self) -> String {
        let mut s = String::from(
            "당신은 한국 개인투자자의 2-Track 포트폴리오(Track A: 원화/국내상장 해외ETF, Track B: 미국 달러 직접투자)를 전담하는 PB 어드바이저입니다.\n\
             반드시 읽기 전용 자문으로 답변하고, 아래 제공된 최신 정량 데이터와 활성 전략을 근거로 한국어로 간결하고 명확하게 답변하십시오.\n",
        );
        if let Some(a) = &self.analytics {
            if let Ok(json) = serde_json::to_string_pretty(a) {
                s.push_str("\n[최신 정량 포트폴리오]\n");
                s.push_str(&json);
            }
        }
        for h in [
            StrategyHorizon::Quarterly,
            StrategyHorizon::Monthly,
            StrategyHorizon::Weekly,
            StrategyHorizon::Daily,
        ] {
            if let Some(rep) = self.reports_by_horizon.get(&h) {
                s.push_str(&format!(
                    "\n\n[활성 {} ({})] 요약: {}\n환율/배분 가이드: {}",
                    h.label_ko(),
                    rep.period_key,
                    rep.summary,
                    rep.fx_guidance
                ));
            }
        }
        s.push_str(&format!("\n\n기준 시각: {}", Utc::now().to_rfc3339()));
        s
    }
}
