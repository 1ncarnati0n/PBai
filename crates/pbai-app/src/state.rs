use std::collections::HashMap;
use std::sync::Arc;

use chrono::Utc;
use ely_gpui_component::forms::{InputEvent, TextInput};
use ely_gpui_component::theme::{Mode, Theme};
use gpui::{AppContext, Context, Entity, FocusHandle, Subscription, Window};
use pbai_claude::{AnalysisContext, ClaudeClient, OpenAiSubagentClient};
use pbai_core::{
    compute_analytics, ActionStatus, AgentPreset, AgentRole, AgentRoutingPolicy, AppConfig,
    AssetClass, AssetClassificationOverride, ClaudeModelInfo, FxExposure, IpsPolicy,
    PipelineKind, PortfolioAnalytics, PortfolioSnapshot, ProcessTracker, ProgressHook,
    ProgressSnapshot, StrategyAction, StrategyHorizon, StrategyReport, Track,
};
use pbai_storage::{ReportSummary, Storage};
use pbai_toss::{LiveTossClient, MockTossClient, TossDataProvider};
use rust_decimal::Decimal;
use secrecy::SecretString;
use tracing::warn;
use uuid::Uuid;

use crate::runtime::TokioBridge;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ActivePage {
    Dashboard,
    Portfolio,
    Strategy,
    Advisor,
    Settings,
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
    pub analytics: Option<PortfolioAnalytics>,
    pub reports_by_horizon: HashMap<StrategyHorizon, StrategyReport>,
    pub report_history: Vec<ReportSummary>,
    pub actions: Vec<StrategyAction>,
    pub active_page: ActivePage,
    pub track_filter: TrackFilter,
    pub data_source: DataSource,
    pub selected_horizon: StrategyHorizon,
    pub selected_symbol: Option<String>,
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
    pub dark_mode: bool,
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

        let sub = cx.subscribe(&advisor_input, |this, input, event: &InputEvent, cx| {
            if *event == InputEvent::Submit {
                let text = input.read(cx).text().trim().to_string();
                if !text.is_empty() && !this.is_chatting {
                    input.update(cx, |state, cx| state.set_text("", cx));
                    this.send_advisor_question(text, cx);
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
            analytics: None,
            reports_by_horizon: HashMap::new(),
            report_history: Vec::new(),
            actions: Vec::new(),
            active_page: ActivePage::Dashboard,
            track_filter: TrackFilter::All,
            data_source,
            selected_horizon: StrategyHorizon::Daily,
            selected_symbol: None,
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
            dark_mode: true,
            _subscriptions: vec![sub],
        };

        app.load_from_storage();

        if app.latest_snapshot.is_none() && app.data_source == DataSource::Mock {
            app.refresh_portfolio(cx);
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

    pub fn toggle_theme(&mut self, cx: &mut Context<Self>) {
        self.dark_mode = !self.dark_mode;
        let mode = if self.dark_mode {
            Mode::Dark
        } else {
            Mode::Light
        };
        Theme::set_mode_now(mode, cx);
        cx.notify();
    }

    pub fn toggle_data_source(&mut self, cx: &mut Context<Self>) {
        self.data_source = match self.data_source {
            DataSource::Live => DataSource::Mock,
            DataSource::Mock => DataSource::Live,
        };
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
                                    app.latest_snapshot = Some(snap);
                                    app.analytics = Some(analytics);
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

    pub fn cycle_agent_effort(&mut self, role: AgentRole, cx: &mut Context<Self>) {
        self.agent_policy.cycle_profile_effort(role);
        cx.notify();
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
