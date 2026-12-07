use std::collections::HashMap;
use std::sync::Arc;

use chrono::Utc;
use ely_gpui_component::forms::{InputEvent, TextInput};
use ely_gpui_component::theme::{Mode, Theme};
use gpui::{AppContext, Context, Entity, FocusHandle, Subscription, Window};
use pbai_claude::{AnalysisContext, ClaudeClient};
use pbai_core::{
    compute_analytics, ActionStatus, AppConfig, AssetClass, AssetClassificationOverride,
    FxExposure, IpsPolicy, PortfolioAnalytics, PortfolioSnapshot, StrategyAction,
    StrategyHorizon, StrategyReport, Track,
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

pub struct PbaiApp {
    pub focus_handle: FocusHandle,
    pub bridge: TokioBridge,
    pub config: AppConfig,
    pub ips: IpsPolicy,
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
    pub status_message: Option<(bool, String)>,
    pub advisor_messages: Vec<(String, String)>,
    pub advisor_streaming: String,
    pub is_chatting: bool,
    pub claude_key_input: Entity<TextInput>,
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
                    model_daily: "claude-sonnet-4-6".to_string(),
                    model_strategic: "claude-opus-4-6".to_string(),
                    base_url: "https://api.anthropic.com".to_string(),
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
            status_message: None,
            advisor_messages: Vec::new(),
            advisor_streaming: String::new(),
            is_chatting: false,
            claude_key_input,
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
                let prev_key = self.config.claude.api_key.clone();
                self.config = new_cfg;
                if self.config.claude.api_key.is_none() {
                    self.config.claude.api_key = prev_key;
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

        let (tx, rx) =
            async_channel::bounded::<Result<(PortfolioSnapshot, PortfolioAnalytics), String>>(1);

        self.bridge.spawn(async move {
            let result = async {
                let provider: Arc<dyn TossDataProvider> = match source {
                    DataSource::Mock => Arc::new(MockTossClient::new(toss_cfg.default_usd_krw_rate)),
                    DataSource::Live => {
                        Arc::new(LiveTossClient::new(toss_cfg).map_err(|e| e.to_string())?)
                    }
                };
                let snap = provider
                    .fetch_portfolio_snapshot(&overrides)
                    .await
                    .map_err(|e| e.to_string())?;
                let store = Storage::open(&db_path).map_err(|e| e.to_string())?;
                let prior = store.snapshot_before(snap.captured_at).ok().flatten();
                store.save_snapshot(&snap).map_err(|e| e.to_string())?;
                let analytics = compute_analytics(&snap, &ips, prior.as_ref());
                Ok::<_, String>((snap, analytics))
            }
            .await;

            let _ = tx.send(result).await;
        });

        cx.spawn(async move |this, cx| {
            if let Ok(res) = rx.recv().await {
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

        let ctx_payload = AnalysisContext {
            horizon,
            analytics,
            ips: self.ips.clone(),
            upper_reports,
            latest_same_horizon_report: latest_same,
            user_note: None,
        };

        self.selected_horizon = horizon;
        self.is_analyzing = true;
        self.streaming_text.clear();
        self.status_message = Some((
            false,
            format!("Claude {} 분석 스트리밍 중...", horizon.label_ko()),
        ));
        cx.notify();

        enum StreamMsg {
            Chunk(String),
            Done(Result<StrategyReport, String>),
        }

        let db_path = self.config.storage.db_path.clone();
        let (tx, rx) = async_channel::unbounded::<StreamMsg>();

        self.bridge.spawn(async move {
            let outcome = match ClaudeClient::new(claude_cfg) {
                Ok(client) => {
                    let tx_chunk = tx.clone();
                    match client
                        .analyze_streaming(&ctx_payload, |chunk| {
                            let _ = tx_chunk.try_send(StreamMsg::Chunk(chunk.to_string()));
                        })
                        .await
                    {
                        Ok(report) => match Storage::open(&db_path) {
                            Ok(mut store) => match store.save_strategy_report(&report) {
                                Ok(()) => Ok(report),
                                Err(e) => Err(format!("리포트 저장 실패: {e}")),
                            },
                            Err(e) => Err(format!("DB 열기 실패: {e}")),
                        },
                        Err(e) => Err(format!("Claude 분석 오류: {e}")),
                    }
                }
                Err(e) => Err(e.to_string()),
            };
            let _ = tx.send(StreamMsg::Done(outcome)).await;
        });

        cx.spawn(async move |this, cx| {
            while let Ok(msg) = rx.recv().await {
                match msg {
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

        enum ChatMsg {
            Chunk(String),
            Done(Result<(String, u64, u64), String>),
        }

        let (tx, rx) = async_channel::unbounded::<ChatMsg>();
        self.bridge.spawn(async move {
            let outcome = match ClaudeClient::new(claude_cfg) {
                Ok(client) => {
                    let tx_c = tx.clone();
                    client
                        .chat_streaming(&system_ctx, &history, |chunk| {
                            let _ = tx_c.try_send(ChatMsg::Chunk(chunk.to_string()));
                        })
                        .await
                        .map_err(|e| e.to_string())
                }
                Err(e) => Err(e.to_string()),
            };
            let _ = tx.send(ChatMsg::Done(outcome)).await;
        });

        cx.spawn(async move |this, cx| {
            while let Ok(msg) = rx.recv().await {
                match msg {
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
