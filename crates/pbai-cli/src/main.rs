use std::collections::BTreeMap;
use std::io::{self, Write};
use std::sync::Arc;

use anyhow::{anyhow, Result};
use chrono::Utc;
use clap::{Parser, Subcommand, ValueEnum};
use pbai_claude::{
    build_advisor_system_prompt, build_user_prompt, run_subagent_preanalysis, AnalysisContext,
    ClaudeClient, OpenAiSubagentClient,
};
use pbai_core::{
    compute_analytics, compute_portfolio_quant, compute_technicals, run_backtest,
    simulate_rebalance, ActionStatus, AgentPreset, AgentRole, AgentRoutingPolicy, AppConfig,
    BacktestConfig, DataSource, EffortLevel, OhlcBar, PipelineKind, PortfolioAnalytics, ProcessTracker,
    ProgressHook, ProgressSnapshot, RebalanceMode, RebalanceRequest, RebalanceSchedule,
    StrategyHorizon, StrategyReport, Track, WatchlistItem,
};
use pbai_storage::Storage;
use pbai_toss::{LiveTossClient, MockTossClient, TossDataProvider};
use rust_decimal::{dec, Decimal};
use tracing_subscriber::EnvFilter;

#[derive(Parser)]
#[command(
    name = "pbai",
    version,
    about = "PBai - 토스증권 Open API(읽기 전용) + Claude 2-Track 투자 전략 CLI"
)]
struct Cli {
    #[command(subcommand)]
    command: Commands,
}

#[derive(Subcommand)]
enum Commands {
    /// .env 설정, SQLite 상태 및 토스 API 연결을 점검합니다.
    Check {
        /// 실제 토스증권 Open API 토큰 발급 및 계좌 목록 조회까지 테스트합니다.
        #[arg(long)]
        live: bool,
    },
    /// 토스증권 Open API 허용 IP 등록용 현재 공인 IP를 조회합니다.
    Ip,
    /// 계좌 보유 자산과 2-Track(Track A 원화 / Track B 미국달러) 정량 분석을 출력하고 스냅샷을 저장합니다.
    Portfolio {
        /// 실제 토스 API 대신 Mock 2-Track 포트폴리오를 사용합니다.
        #[arg(long)]
        mock: bool,
    },
    /// 일/주/월/분기 계층형 Claude 전략 분석을 실행하고 결과를 SQLite에 저장합니다.
    Analyze {
        horizon: HorizonArg,
        /// 실제 토스 API 대신 Mock 포트폴리오를 사용합니다.
        #[arg(long)]
        mock: bool,
        /// 분석 시 Claude에 함께 전달할 추가 메모 또는 질문입니다.
        #[arg(long)]
        note: Option<String>,
        /// LLM API를 호출하거나 DB에 저장하지 않고 생성될 프롬프트 컨텍스트만 검증합니다.
        #[arg(long)]
        dry_run: bool,
    },
    /// 2-Track·퀀트·리밸런싱 컨텍스트를 주입한 단발성 AI 어드바이저 질의를 실행합니다.
    Ask {
        question: String,
        #[arg(long)]
        mock: bool,
        /// LLM API를 호출하지 않고 어드바이저 시스템 컨텍스트 구성만 점검합니다.
        #[arg(long)]
        dry_run: bool,
    },
    /// 관심종목(Watchlist)을 SQLite에 추가·조회·삭제합니다.
    Watchlist {
        #[command(subcommand)]
        sub: WatchlistCommands,
    },
    /// 저장된 전략 리포트와 미완료 액션 체크리스트를 조회합니다.
    History {
        #[arg(long)]
        horizon: Option<HorizonArg>,
        #[arg(long, default_value_t = 10)]
        limit: usize,
    },
    /// 전략 액션 아이템의 수동 실행 상태를 변경합니다 (done | skip | pending).
    Action {
        /// 액션 UUID 전체 또는 앞자리 접두사 (예: 8자리)
        id_prefix: String,
        status: ActionStatusArg,
        #[arg(long)]
        note: Option<String>,
    },
    /// 투자정책서(IPS) 설정을 관리합니다.
    Ips {
        #[command(subcommand)]
        sub: IpsCommands,
    },
    /// 현재 Claude API 키로 호출 가능한 최신 모델 목록(/v1/models)을 조회합니다.
    Models,
    /// 역할별 Claude 에이전트 모델 라우팅 정책을 조회하거나 프리셋/모델을 변경합니다.
    Agents {
        #[command(subcommand)]
        sub: AgentCommands,
    },
    /// 특정 종목의 일봉 캔들 및 Rust 정량 기술지표(MA20/60, RSI14, 변동성, MDD)를 조회합니다.
    Candles {
        symbol: String,
        #[arg(long, default_value_t = 60)]
        count: usize,
        #[arg(long)]
        mock: bool,
    },
    /// 보유 종목 일봉 기반 포트폴리오 리스크(Sharpe, Sortino, MDD, 95% VaR/CVaR, 상관계수 행렬)를 계산합니다.
    Quant {
        #[arg(long, default_value_t = 90)]
        count: usize,
        #[arg(long, default_value_t = 3.5)]
        rf: f64,
        #[arg(long)]
        mock: bool,
    },
    /// 2-Track 현금 우선(Cash-First) 리밸런싱 시뮬레이션을 실행합니다.
    Rebalance {
        /// 신규 투입 예산(원). 미지정 시 IPS 월 적립금을 사용합니다.
        #[arg(long)]
        budget: Option<i64>,
        /// 최소 현금 비중을 초과한 보유 현금도 배분에 함께 활용합니다.
        #[arg(long)]
        excess_cash: bool,
        /// 단일 종목 비중 상한 초과분을 일부 축소(Trim)하고 재투자합니다.
        #[arg(long)]
        trim: bool,
        /// 시뮬레이션 결과를 SQLite에 저장합니다.
        #[arg(long)]
        save: bool,
        #[arg(long)]
        mock: bool,
    },
    /// 보유 종목 일봉 데이터로 멀티자산 백테스트(선택 전략 vs Buy & Hold)를 실행합니다.
    Backtest {
        #[arg(long, value_enum, default_value_t = ScheduleArg::Monthly)]
        schedule: ScheduleArg,
        /// Threshold 전략일 때 괴리율 임계치 (%p)
        #[arg(long, default_value_t = 5.0)]
        threshold: f64,
        /// 초기 투자 원금 (원)
        #[arg(long, default_value_t = 10_000_000)]
        capital: i64,
        /// 21거래일마다 추가 적립할 월 적립금 (원)
        #[arg(long, default_value_t = 0)]
        dca: i64,
        #[arg(long, default_value_t = 120)]
        count: usize,
        /// 백테스트 결과를 SQLite에 저장합니다.
        #[arg(long)]
        save: bool,
        #[arg(long)]
        mock: bool,
    },
}

#[derive(Clone, Copy, ValueEnum)]
enum ScheduleArg {
    BuyAndHold,
    Monthly,
    Quarterly,
    Threshold,
}

#[derive(Subcommand)]
enum WatchlistCommands {
    /// 저장된 관심종목 목록을 출력합니다.
    List,
    /// 관심종목을 추가 또는 갱신합니다.
    Add {
        symbol: String,
        name: String,
        /// 트랙 지정 (a = Track A 원화, b = Track B 미국달러)
        #[arg(long, default_value = "a")]
        track: String,
        #[arg(long)]
        note: Option<String>,
    },
    /// 관심종목을 삭제합니다.
    Remove { symbol: String },
}

#[derive(Subcommand)]
enum IpsCommands {
    /// 현재 저장된 투자정책서(IPS)를 표시합니다.
    Show,
}

#[derive(Subcommand)]
enum AgentCommands {
    /// 현재 역할별 Claude 에이전트 구성을 출력합니다.
    Show,
    /// 프리셋 프로파일(max | balanced | saver)을 적용합니다.
    Preset {
        preset: PresetArg,
        /// `/v1/models` 실시간 조회 결과에 맞춰 최신 모델 ID로 자동 매핑합니다.
        #[arg(long)]
        sync: bool,
    },
    /// 특정 에이전트 역할의 모델 ID 및 추론 강도(effort)를 설정합니다.
    Set {
        role: AgentRoleArg,
        model_id: String,
        #[arg(long)]
        effort: Option<EffortArg>,
    },
}

#[derive(Clone, Copy, ValueEnum)]
enum PresetArg {
    Max,
    Balanced,
    Saver,
}

impl From<PresetArg> for AgentPreset {
    fn from(value: PresetArg) -> Self {
        match value {
            PresetArg::Max => AgentPreset::Max,
            PresetArg::Balanced => AgentPreset::Balanced,
            PresetArg::Saver => AgentPreset::Saver,
        }
    }
}

#[derive(Clone, Copy, ValueEnum)]
enum AgentRoleArg {
    Quarterly,
    Monthly,
    Weekly,
    Daily,
    Advisor,
    Classifier,
}

impl From<AgentRoleArg> for AgentRole {
    fn from(value: AgentRoleArg) -> Self {
        match value {
            AgentRoleArg::Quarterly => AgentRole::QuarterlyCio,
            AgentRoleArg::Monthly => AgentRole::MonthlyAllocator,
            AgentRoleArg::Weekly => AgentRole::WeeklyReviewer,
            AgentRoleArg::Daily => AgentRole::DailyDesk,
            AgentRoleArg::Advisor => AgentRole::AdvisorChat,
            AgentRoleArg::Classifier => AgentRole::ClassifierSummarizer,
        }
    }
}

#[derive(Clone, Copy, ValueEnum)]
enum EffortArg {
    Low,
    Medium,
    High,
    Max,
}

impl From<EffortArg> for EffortLevel {
    fn from(value: EffortArg) -> Self {
        match value {
            EffortArg::Low => EffortLevel::Low,
            EffortArg::Medium => EffortLevel::Medium,
            EffortArg::High => EffortLevel::High,
            EffortArg::Max => EffortLevel::Max,
        }
    }
}

#[derive(Clone, Copy, ValueEnum)]
enum HorizonArg {
    Daily,
    Weekly,
    Monthly,
    Quarterly,
}

impl From<HorizonArg> for StrategyHorizon {
    fn from(value: HorizonArg) -> Self {
        match value {
            HorizonArg::Daily => StrategyHorizon::Daily,
            HorizonArg::Weekly => StrategyHorizon::Weekly,
            HorizonArg::Monthly => StrategyHorizon::Monthly,
            HorizonArg::Quarterly => StrategyHorizon::Quarterly,
        }
    }
}

#[derive(Clone, Copy, ValueEnum)]
enum ActionStatusArg {
    Done,
    Skip,
    Pending,
}

impl From<ActionStatusArg> for ActionStatus {
    fn from(value: ActionStatusArg) -> Self {
        match value {
            ActionStatusArg::Done => ActionStatus::Completed,
            ActionStatusArg::Skip => ActionStatus::Skipped,
            ActionStatusArg::Pending => ActionStatus::Pending,
        }
    }
}

#[tokio::main]
async fn main() -> Result<()> {
    tracing_subscriber::fmt()
        .with_env_filter(
            EnvFilter::try_from_default_env().unwrap_or_else(|_| EnvFilter::new("warn")),
        )
        .init();

    let cli = Cli::parse();
    let cfg = AppConfig::from_env()?;

    match cli.command {
        Commands::Check { live } => cmd_check(&cfg, live).await?,
        Commands::Ip => cmd_ip().await?,
        Commands::Portfolio { mock } => cmd_portfolio(&cfg, mock).await?,
        Commands::Analyze {
            horizon,
            mock,
            note,
            dry_run,
        } => cmd_analyze(&cfg, horizon.into(), mock, note, dry_run).await?,
        Commands::Ask {
            question,
            mock,
            dry_run,
        } => cmd_ask(&cfg, &question, mock, dry_run).await?,
        Commands::Watchlist { sub } => match sub {
            WatchlistCommands::List => cmd_watchlist_list(&cfg)?,
            WatchlistCommands::Add {
                symbol,
                name,
                track,
                note,
            } => cmd_watchlist_add(&cfg, &symbol, &name, &track, note.as_deref())?,
            WatchlistCommands::Remove { symbol } => cmd_watchlist_remove(&cfg, &symbol)?,
        },
        Commands::History { horizon, limit } => {
            cmd_history(&cfg, horizon.map(Into::into), limit)?
        }
        Commands::Action {
            id_prefix,
            status,
            note,
        } => cmd_action(&cfg, &id_prefix, status.into(), note.as_deref())?,
        Commands::Ips { sub } => match sub {
            IpsCommands::Show => cmd_ips_show(&cfg)?,
        },
        Commands::Models => cmd_models(&cfg).await?,
        Commands::Agents { sub } => match sub {
            AgentCommands::Show => cmd_agents_show(&cfg)?,
            AgentCommands::Preset { preset, sync } => {
                cmd_agents_preset(&cfg, preset.into(), sync).await?
            }
            AgentCommands::Set {
                role,
                model_id,
                effort,
            } => cmd_agents_set(&cfg, role.into(), model_id, effort.map(Into::into))?,
        },
        Commands::Candles {
            symbol,
            count,
            mock,
        } => cmd_candles(&cfg, &symbol, count, mock).await?,
        Commands::Quant { count, rf, mock } => cmd_quant(&cfg, count, rf, mock).await?,
        Commands::Rebalance {
            budget,
            excess_cash,
            trim,
            save,
            mock,
        } => cmd_rebalance(&cfg, budget, excess_cash, trim, save, mock).await?,
        Commands::Backtest {
            schedule,
            threshold,
            capital,
            dca,
            count,
            save,
            mock,
        } => cmd_backtest(&cfg, schedule, threshold, capital, dca, count, save, mock).await?,
    }

    Ok(())
}

async fn cmd_check(cfg: &AppConfig, live: bool) -> Result<()> {
    println!("=== PBai 환경 점검 ===");
    println!(
        "- .env 로드: {}",
        if cfg.env_file_loaded {
            "성공"
        } else {
            "미발견 (환경변수 또는 --mock 사용)"
        }
    );
    println!(
        "- 토스증권 Open API 키: {}",
        if cfg.toss.is_configured() {
            "설정됨"
        } else {
            "미설정"
        }
    );
    println!(
        "- Claude API 키: {}",
        if cfg.claude.is_configured() {
            "설정됨"
        } else {
            "미설정"
        }
    );
    println!(
        "- OpenAI GPT 키 (선택·서브에이전트): {} (기본 모델: {})",
        if cfg.openai.is_configured() {
            "설정됨"
        } else {
            "미설정"
        },
        cfg.openai.subagent_model
    );
    println!(
        "- Claude 모델: 일간={}, 전략(주/월/분기)={}",
        cfg.claude.model_daily, cfg.claude.model_strategic
    );
    println!("- SQLite DB 경로: {}", cfg.storage.db_path.display());

    let store = Storage::open(&cfg.storage.db_path)?;
    let snaps = store.list_snapshots(1)?;
    println!(
        "- DB 연결: 정상 (저장된 스냅샷: {}건)",
        if snaps.is_empty() { "0" } else { "1+" }
    );

    if live || (cfg.toss.is_configured() && live) {
        println!("\n토스증권 Open API 실연결 테스트 중...");
        let client = LiveTossClient::new(cfg.toss.clone())?;
        let accounts = client.list_accounts().await?;
        println!("연결 성공! 조회된 계좌 {}개:", accounts.len());
        for acc in accounts {
            println!(
                "  - seq={} | type={} | no={}",
                acc.account_seq, acc.account_type, acc.account_no
            );
        }
    }

    Ok(())
}

async fn cmd_ip() -> Result<()> {
    let client = reqwest::Client::builder()
        .timeout(std::time::Duration::from_secs(10))
        .build()?;
    let ip = client
        .get("https://api.ipify.org")
        .send()
        .await?
        .error_for_status()?
        .text()
        .await?;
    println!("현재 공인 IP: {}", ip.trim());
    println!("토스증권 WTS Open API 설정의 허용 IP 목록에 위 IP가 등록되어 있어야 합니다.");
    Ok(())
}

/// Source whose history a command may compare against; MOCK and LIVE never mix.
fn source_of(mock: bool) -> DataSource {
    if mock {
        DataSource::Mock
    } else {
        DataSource::Live
    }
}

fn make_provider(cfg: &AppConfig, mock: bool) -> Result<Arc<dyn TossDataProvider>> {
    if mock {
        Ok(Arc::new(MockTossClient::new(cfg.toss.default_usd_krw_rate)))
    } else {
        Ok(Arc::new(LiveTossClient::new(cfg.toss.clone())?))
    }
}

struct TerminalProgressHook;

impl ProgressHook for TerminalProgressHook {
    fn on_progress(&self, snap: ProgressSnapshot) {
        let filled = ((snap.percent as usize) * 20) / 100;
        let empty = 20_usize.saturating_sub(filled);
        let bar = format!("{}{}", "█".repeat(filled), "░".repeat(empty));
        let detail = snap.detail.as_deref().unwrap_or("");
        eprintln!(
            "[{bar}] {:>3}% ({}/{}) {} {}",
            snap.percent, snap.current_step, snap.total_steps, snap.active_label, detail
        );
    }
}

async fn cmd_portfolio(cfg: &AppConfig, mock: bool) -> Result<()> {
    let hook: Arc<dyn ProgressHook> = Arc::new(TerminalProgressHook);
    let mut tracker = ProcessTracker::new(
        PipelineKind::PortfolioSync,
        "포트폴리오 조회",
        &[
            ("init", "설정·오버라이드 로드"),
            ("fetch", "토스증권 스냅샷 조회"),
            ("analytics", "2-Track 정량 분석"),
            ("save", "SQLite 스냅샷 저장"),
        ],
        hook,
    );

    tracker.start_stage(0, None);
    let store = Storage::open(&cfg.storage.db_path)?;
    let overrides = store.list_asset_overrides()?;
    let ips = store.get_ips_policy()?;
    let prior = store.latest_complete_snapshot(source_of(mock))?;
    tracker.complete_stage(0, None);

    tracker.start_stage(1, Some(if mock { "MOCK" } else { "LIVE" }.to_string()));
    let provider = make_provider(cfg, mock)?;
    let snapshot = match provider.fetch_portfolio_snapshot(&overrides).await {
        Ok(s) => s,
        Err(e) => {
            tracker.fail_stage(1, e.to_string());
            return Err(e.into());
        }
    };
    tracker.complete_stage(1, Some(format!("{}종목", snapshot.holdings.len())));

    tracker.start_stage(2, None);
    let analytics = compute_analytics(&snapshot, &ips, prior.as_ref());
    tracker.complete_stage(2, None);

    tracker.start_stage(3, None);
    store.save_snapshot(&snapshot)?;
    tracker.complete_stage(3, None);
    tracker.finish(Some("포트폴리오 업데이트 완료".to_string()));

    print_analytics_dashboard(&analytics, mock);
    Ok(())
}

async fn cmd_analyze(
    cfg: &AppConfig,
    horizon: StrategyHorizon,
    mock: bool,
    note: Option<String>,
    dry_run: bool,
) -> Result<()> {
    let hook: Arc<dyn ProgressHook> = Arc::new(TerminalProgressHook);
    let mut tracker = ProcessTracker::new(
        PipelineKind::StrategyAnalysis,
        format!("{} 전략 파이프라인", horizon.label_ko()),
        &[
            ("fetch", "계좌 스냅샷 · 일봉 조회"),
            ("analytics", "2-Track · 퀀트 · 리밸런싱 계산"),
            ("context", "상위 전략 · IPS 로드"),
            ("subagent", "서브에이전트 사전 점검 (Claude/GPT)"),
            ("claude", "Claude 메인 전략 스트리밍"),
            ("save", "SQLite 리포트 저장"),
        ],
        hook,
    );

    let mut store = Storage::open(&cfg.storage.db_path)?;
    let overrides = store.list_asset_overrides()?;
    let ips = store.get_ips_policy()?;
    let prior = store.latest_complete_snapshot(source_of(mock))?;

    tracker.start_stage(0, Some(if mock { "MOCK" } else { "LIVE" }.to_string()));
    let provider = make_provider(cfg, mock)?;
    let snapshot = match provider.fetch_portfolio_snapshot(&overrides).await {
        Ok(s) => s,
        Err(e) => {
            tracker.fail_stage(0, e.to_string());
            return Err(e.into());
        }
    };
    if !dry_run {
        store.save_snapshot(&snapshot)?;
    }

    let mut candles_map: BTreeMap<String, Vec<OhlcBar>> = BTreeMap::new();
    for h in &snapshot.holdings {
        if let Ok(bars) = fetch_symbol_bars(&provider, &h.symbol, 60).await {
            if !bars.is_empty() {
                candles_map.insert(h.symbol.clone(), bars);
            }
        }
    }
    tracker.complete_stage(
        0,
        Some(format!("{}종목 · 일봉 {}종", snapshot.holdings.len(), candles_map.len())),
    );

    tracker.start_stage(1, None);
    let analytics = compute_analytics(&snapshot, &ips, prior.as_ref());
    let quant_report = compute_portfolio_quant(&analytics, &candles_map, dec!(3.5));
    let rebalance_result = simulate_rebalance(
        &analytics,
        &ips,
        &RebalanceRequest {
            new_cash_krw: ips.monthly_contribution_krw,
            ..Default::default()
        },
    );
    let rebalance_plan = rebalance_result.as_ref().ok().cloned();
    tracker.complete_stage(1, Some(format!("Sharpe {}", quant_report.sharpe_ratio)));

    tracker.start_stage(2, None);
    let mut upper_reports = Vec::new();
    for upper_h in horizon.upper_horizons() {
        if let Some(rep) = store.latest_report_for_horizon(upper_h)? {
            upper_reports.push(rep);
        }
    }
    let latest_same = store.latest_report_for_horizon(horizon)?;
    let mut policy = store.get_agent_routing_policy()?;
    cfg.apply_agent_env_overrides(&mut policy);
    let role = AgentRole::from_horizon(horizon);
    let profile = policy.profile_for(role);
    let subagent_profile = policy.profile_for(AgentRole::ClassifierSummarizer);
    tracker.complete_stage(2, Some(format!("상위전략 {}건", upper_reports.len())));

    if dry_run {
        tracker.skip_stage(3, "dry-run (서브에이전트 호출 생략)");
        tracker.skip_stage(4, "dry-run (Claude 호출 생략)");
        tracker.skip_stage(5, "dry-run (DB 저장 생략)");
        let ctx = AnalysisContext {
            horizon,
            analytics: analytics.clone(),
            ips,
            upper_reports,
            latest_same_horizon_report: latest_same,
            quant_report: Some(quant_report.clone()),
            rebalance_plan: rebalance_plan.clone(),
            subagent_brief: None,
            user_note: note,
        };
        let prompt = build_user_prompt(&ctx);
        tracker.finish(Some("Dry-Run 프롬프트 검증 완료".to_string()));
        println!(
            "=== PBai Strategy Dry-Run ({}, {}) ===",
            horizon.label_ko(),
            if mock { "MOCK" } else { "LIVE" }
        );
        println!(
            "- 서브에이전트 라우팅: {} ({})",
            subagent_profile.model_id,
            subagent_profile.provider.label_ko()
        );
        println!(
            "- 프롬프트 길이: {} chars (약 {} tokens 추정)",
            prompt.chars().count(),
            prompt.chars().count() / 4
        );
        println!(
            "- 퀀트 주입: {}거래일, Sharpe {}, VaR(95%) {}%, DR {}, 경고 {}건",
            quant_report.aligned_days,
            quant_report.sharpe_ratio,
            quant_report.var_95_daily_pct,
            quant_report.diversification_ratio,
            quant_report.warnings.len()
        );
        match &rebalance_result {
            Ok(plan) => println!(
                "- 리밸런싱 주입: 예산 {}원, L1 괴리 {}%p -> {}%p, 제안 {}건",
                fmt_num(plan.total_deployable_krw),
                plan.drift_l1_before_pct,
                plan.drift_l1_after_pct,
                plan.suggestions.len()
            ),
            Err(withheld) => println!("- 리밸런싱 주입 안 함: {withheld}"),
        }
        for n in analytics.data_quality.notices() {
            println!("- 자료 품질: {n}");
        }
        return Ok(());
    }

    // Missing or estimated inputs: stop before any paid model call (subagent included).
    if !analytics.data_quality.is_complete() {
        let msg = incomplete_strategy_message(&analytics.data_quality);
        tracker.fail_stage(3, msg.clone());
        return Err(anyhow!(msg));
    }

    let subagent_brief = if cfg.claude.is_configured() || cfg.openai.is_configured() {
        tracker.start_stage(
            3,
            Some(format!(
                "{} ({})",
                subagent_profile.model_id,
                subagent_profile.provider.label_ko()
            )),
        );
        match run_subagent_preanalysis(
            &cfg.claude,
            &cfg.openai,
            &subagent_profile,
            &analytics,
            &ips,
            horizon,
            Some(&quant_report),
            rebalance_plan.as_ref(),
        )
        .await
        {
            Ok(res) => {
                let fb_tag = if res.used_fallback { " [폴백]" } else { "" };
                tracker.complete_stage(
                    3,
                    Some(format!(
                        "{} · tokens {}/{}{}",
                        res.model_id, res.input_tokens, res.output_tokens, fb_tag
                    )),
                );
                Some(res.brief)
            }
            Err(e) => {
                tracker.skip_stage(3, format!("서브에이전트 생략: {e}"));
                None
            }
        }
    } else {
        tracker.skip_stage(3, "ANTHROPIC_API_KEY / OPENAI_API_KEY 모두 미설정 (건너뜀)");
        None
    };

    let ctx = AnalysisContext {
        horizon,
        analytics: analytics.clone(),
        ips,
        upper_reports,
        latest_same_horizon_report: latest_same,
        quant_report: Some(quant_report),
        rebalance_plan,
        subagent_brief,
        user_note: note,
    };

    tracker.start_stage(
        4,
        Some(format!("{} ({})", profile.model_id, profile.effort.as_str())),
    );
    let claude = ClaudeClient::new(cfg.claude.clone())?;
    println!(
        "=== {} 분석 시작 (에이전트: {}, 모델: {}, effort: {}) ===\n",
        horizon.label_ko(),
        role.label_ko(),
        profile.model_id,
        profile.effort.as_str()
    );

    let report = match claude
        .analyze_streaming(&ctx, &profile, |chunk| {
            print!("{chunk}");
            let _ = io::stdout().flush();
        })
        .await
    {
        Ok(r) => r,
        Err(e) => {
            tracker.fail_stage(4, e.to_string());
            return Err(e.into());
        }
    };
    tracker.complete_stage(
        4,
        Some(format!("tokens {}/{}", report.input_tokens, report.output_tokens)),
    );

    println!("\n");
    tracker.start_stage(5, None);
    store.save_strategy_report(&report)?;
    tracker.complete_stage(5, None);
    tracker.finish(Some(format!("액션 {}건 저장", report.actions.len())));

    print_saved_report_summary(&report);
    Ok(())
}

fn cmd_history(
    cfg: &AppConfig,
    horizon: Option<StrategyHorizon>,
    limit: usize,
) -> Result<()> {
    let store = Storage::open(&cfg.storage.db_path)?;
    let reports = store.list_reports(horizon, limit)?;
    println!("=== 저장된 전략 리포트 ({}건) ===", reports.len());
    if reports.is_empty() {
        println!("(저장된 리포트가 없습니다)");
    } else {
        for r in reports {
            println!(
                "- [{}] {} | {} | {} | {}",
                &r.id.to_string()[..8],
                r.horizon.label_ko(),
                r.period_key,
                r.created_at.format("%Y-%m-%d %H:%M"),
                r.summary
            );
        }
    }

    let pending = store.list_actions(Some(ActionStatus::Pending), limit)?;
    println!("\n=== 미완료 액션 체크리스트 ({}건) ===", pending.len());
    if pending.is_empty() {
        println!("(대기 중인 액션이 없습니다)");
    } else {
        for a in pending {
            println!(
                "- [{}] ({:?}/{:?}) {} {} | {}",
                &a.id.to_string()[..8],
                a.horizon,
                a.priority,
                a.action_kind.as_str(),
                a.symbol.as_deref().unwrap_or("-"),
                a.rationale
            );
        }
    }
    Ok(())
}

fn cmd_action(
    cfg: &AppConfig,
    id_prefix: &str,
    status: ActionStatus,
    note: Option<&str>,
) -> Result<()> {
    let store = Storage::open(&cfg.storage.db_path)?;
    let updated_id = store.update_action_status(id_prefix, status, note)?;
    println!(
        "액션 [{}] 상태가 '{}' 로 업데이트되었습니다.",
        &updated_id.to_string()[..8],
        status.as_str()
    );
    Ok(())
}

fn cmd_ips_show(cfg: &AppConfig) -> Result<()> {
    let store = Storage::open(&cfg.storage.db_path)?;
    let ips = store.get_ips_policy()?;
    println!("=== 투자정책서 (IPS) ===");
    println!(
        "- 트랙 목표 비중: Track A {}% / Track B {}%",
        ips.target_track_a_pct, ips.target_track_b_pct
    );
    println!(
        "- Track A 내부 목표: 국내주 {}% / 국내상장 해외ETF {}% / 원화현금 {}%",
        ips.kr_equity_pct, ips.kr_listed_global_etf_pct, ips.krw_cash_pct
    );
    println!(
        "- Track B 내부 목표: 미국주 {}% / 미국ETF {}% / 달러현금 {}%",
        ips.us_equity_pct, ips.us_etf_pct, ips.usd_cash_pct
    );
    println!(
        "- 리스크 한도: 단일종목 최대 {}% / 총 현금 최소 {}%",
        ips.max_single_holding_pct, ips.min_total_cash_pct
    );
    println!(
        "- 월 적립금: {}원 (환율 기준: 저환율 <= {}원, 고환율 >= {}원)",
        fmt_num(ips.monthly_contribution_krw),
        ips.fx_low_threshold_krw,
        ips.fx_high_threshold_krw
    );
    println!("- 핵심 투자 논리: {}", ips.investment_thesis);
    Ok(())
}

async fn cmd_models(cfg: &AppConfig) -> Result<()> {
    if cfg.claude.is_configured() {
        let claude = ClaudeClient::new(cfg.claude.clone())?;
        let models = claude.list_models().await?;
        println!("=== 사용 가능한 Claude 모델 목록 ({}건) ===", models.len());
        for m in models {
            println!(
                "- {:<34} | {:<28} | {}",
                m.id,
                m.display_name,
                m.created_at.as_deref().unwrap_or("-")
            );
        }
    } else {
        println!("Claude API 키가 미설정되어 Claude 모델 목록을 조회할 수 없습니다.");
    }

    if cfg.openai.is_configured() {
        let gpt = OpenAiSubagentClient::new(cfg.openai.clone())?;
        let gpt_models = gpt.list_gpt_models().await?;
        println!(
            "\n=== 사용 가능한 OpenAI GPT 서브에이전트 후보 모델 ({}건) ===",
            gpt_models.len()
        );
        for m in gpt_models {
            println!("- {:<34} | {}", m.id, m.display_name);
        }
    } else {
        println!("\n(OPENAI_API_KEY 미설정 — 서브에이전트는 Claude 모델 또는 기본 GPT 후보 사용 가능)");
    }
    Ok(())
}

fn cmd_agents_show(cfg: &AppConfig) -> Result<()> {
    let store = Storage::open(&cfg.storage.db_path)?;
    let mut policy = store.get_agent_routing_policy()?;
    cfg.apply_agent_env_overrides(&mut policy);

    println!("=== 멀티 에이전트 라우팅 정책 (Claude 메인 + Claude/GPT 서브에이전트) ===");
    println!(
        "- 활성 프리셋: {}",
        policy
            .active_preset
            .map(|p| p.label_ko())
            .unwrap_or("사용자 지정 (Custom)")
    );
    for role in AgentRole::ALL {
        let p = policy.profile_for(role);
        println!(
            "  * {:<26} | {:<28} | {:<20} | effort={:<6} | max_tokens={}",
            role.label_ko(),
            p.provider.label_ko(),
            p.model_id,
            p.effort.as_str(),
            p.max_tokens
        );
    }
    Ok(())
}

async fn cmd_agents_preset(
    cfg: &AppConfig,
    preset: AgentPreset,
    sync: bool,
) -> Result<()> {
    let claude_catalog = if sync && cfg.claude.is_configured() {
        let claude = ClaudeClient::new(cfg.claude.clone())?;
        claude.list_models().await?
    } else {
        AgentRoutingPolicy::curated_default_models()
    };

    let gpt_catalog = if sync && cfg.openai.is_configured() {
        let gpt = OpenAiSubagentClient::new(cfg.openai.clone())?;
        gpt.list_gpt_models().await?
    } else {
        AgentRoutingPolicy::curated_default_gpt_models()
    };

    let policy =
        AgentRoutingPolicy::from_preset_with_catalogs(preset, &claude_catalog, &gpt_catalog);
    let store = Storage::open(&cfg.storage.db_path)?;
    store.save_agent_routing_policy(&policy)?;
    println!(
        "프리셋 '{}' 을(를) 적용하고 저장했습니다.",
        preset.label_ko()
    );
    cmd_agents_show(cfg)
}

fn cmd_agents_set(
    cfg: &AppConfig,
    role: AgentRole,
    model_id: String,
    effort: Option<EffortLevel>,
) -> Result<()> {
    let store = Storage::open(&cfg.storage.db_path)?;
    let mut policy = store.get_agent_routing_policy()?;
    policy
        .try_set_profile_model(role, model_id.clone())
        .map_err(|e| anyhow!(e))?;
    if let Some(eff) = effort {
        policy.set_profile_effort(role, eff);
    }
    store.save_agent_routing_policy(&policy)?;
    let updated = policy.profile_for(role);
    println!(
        "에이전트 '{}' 설정 업데이트 완료 -> provider={}, model={}, effort={}",
        role.label_ko(),
        updated.provider.label_ko(),
        updated.model_id,
        updated.effort.as_str()
    );
    Ok(())
}

async fn fetch_symbol_bars(
    provider: &Arc<dyn TossDataProvider>,
    symbol: &str,
    count: usize,
) -> Result<Vec<OhlcBar>> {
    let mut dtos = provider.get_candles(symbol, count).await?;
    dtos.reverse();
    Ok(dtos
        .into_iter()
        .map(|d| OhlcBar {
            timestamp: d.timestamp,
            open: d.open_price,
            high: d.high_price,
            low: d.low_price,
            close: d.close_price,
            volume: d.volume.unwrap_or(Decimal::ZERO),
        })
        .collect())
}

async fn cmd_candles(cfg: &AppConfig, symbol: &str, count: usize, mock: bool) -> Result<()> {
    let provider = make_provider(cfg, mock)?;
    let bars = fetch_symbol_bars(&provider, symbol, count).await?;

    println!(
        "=== {} 일봉 캔들 ({}건, {}) ===",
        symbol,
        bars.len(),
        if mock { "MOCK" } else { "LIVE" }
    );
    if let Some(tech) = compute_technicals(symbol, &bars) {
        println!(
            "- 최근 종가: {} | MA20: {} | MA60: {} | RSI(14): {} | 20일 변동성: {}% | 기간 고점 대비 낙폭: {}%",
            tech.last_close,
            tech.ma20.map(|v| v.to_string()).unwrap_or_else(|| "-".into()),
            tech.ma60.map(|v| v.to_string()).unwrap_or_else(|| "-".into()),
            tech.rsi14.map(|v| v.to_string()).unwrap_or_else(|| "-".into()),
            tech.volatility_20d_pct
                .map(|v| v.to_string())
                .unwrap_or_else(|| "-".into()),
            tech.drawdown_from_high_pct
        );
    }
    for bar in bars.iter().rev().take(5) {
        println!(
            "  {} | O={} H={} L={} C={} V={}",
            &bar.timestamp[..10.min(bar.timestamp.len())],
            bar.open,
            bar.high,
            bar.low,
            bar.close,
            bar.volume
        );
    }
    Ok(())
}

async fn cmd_quant(cfg: &AppConfig, count: usize, rf: f64, mock: bool) -> Result<()> {
    let store = Storage::open(&cfg.storage.db_path)?;
    let overrides = store.list_asset_overrides()?;
    let ips = store.get_ips_policy()?;
    let provider = make_provider(cfg, mock)?;
    let snapshot = provider.fetch_portfolio_snapshot(&overrides).await?;
    let analytics = compute_analytics(&snapshot, &ips, None);

    let mut candles_map: BTreeMap<String, Vec<OhlcBar>> = BTreeMap::new();
    for h in &analytics.holdings {
        if let Ok(bars) = fetch_symbol_bars(&provider, &h.symbol, count).await {
            candles_map.insert(h.symbol.clone(), bars);
        }
    }

    let rf_dec = Decimal::from_f64_retain(rf).unwrap_or(dec!(3.5)).round_dp(2);
    let report = compute_portfolio_quant(&analytics, &candles_map, rf_dec);

    println!(
        "=== PBai 포트폴리오 정량 리스크 Tear Sheet ({}, {}거래일) ===",
        if mock { "MOCK" } else { "LIVE" },
        report.aligned_days
    );
    println!(
        "- 연율화 수익률: {}% | 연율화 변동성: {}% | Sharpe: {} | Sortino: {} | Calmar: {}",
        report.annualized_return_pct,
        report.annualized_volatility_pct,
        report.sharpe_ratio,
        report.sortino_ratio,
        report.calmar_ratio
    );
    println!(
        "- MDD: {}% | 1일 95% VaR: {}% ({}원) | CVaR: {}% ({}원)",
        report.max_drawdown_pct,
        report.var_95_daily_pct,
        fmt_num(report.var_95_daily_krw),
        report.cvar_95_daily_pct,
        fmt_num(report.cvar_95_daily_krw)
    );
    println!(
        "- 분산비율(DR): {} | 집중도 HHI: {} | 유효 분산 종목 수: {}",
        report.diversification_ratio, report.herfindahl_hhi, report.effective_num_positions
    );

    println!("\n[종목별 리스크 지표]");
    for a in &report.assets {
        println!(
            "  {:<8} 비중 {:>5}% | 수익 {:>6}% | 변동 {:>6}% | Sharpe {:>5} | MDD {:>6}% | VaR95 {:>5}% ({}봉)",
            a.symbol,
            a.weight_pct,
            a.annualized_return_pct,
            a.annualized_volatility_pct,
            a.sharpe_ratio,
            a.max_drawdown_pct,
            a.var_95_daily_pct,
            a.bars_used
        );
    }

    if !report.correlation.symbols.is_empty() {
        println!(
            "\n[상관관계 행렬 (평균 쌍별 상관계수: {})]",
            report.correlation.avg_pairwise_correlation
        );
        print!("  {:>8}", "");
        for sym in &report.correlation.symbols {
            print!(" {:>7}", sym);
        }
        println!();
        for (i, sym) in report.correlation.symbols.iter().enumerate() {
            print!("  {:<8}", sym);
            for val in &report.correlation.matrix[i] {
                print!(" {:>7}", val);
            }
            println!();
        }
    }

    if !report.warnings.is_empty() {
        println!("\n[리스크 경고]");
        for w in &report.warnings {
            println!("  ! {w}");
        }
    }
    Ok(())
}

async fn cmd_rebalance(
    cfg: &AppConfig,
    budget: Option<i64>,
    excess_cash: bool,
    trim: bool,
    save: bool,
    mock: bool,
) -> Result<()> {
    let store = Storage::open(&cfg.storage.db_path)?;
    let overrides = store.list_asset_overrides()?;
    let ips = store.get_ips_policy()?;
    let provider = make_provider(cfg, mock)?;
    let snapshot = provider.fetch_portfolio_snapshot(&overrides).await?;
    let analytics = compute_analytics(&snapshot, &ips, None);

    let new_cash_krw = budget
        .map(Decimal::from)
        .unwrap_or(ips.monthly_contribution_krw);
    let mode = if trim {
        RebalanceMode::CashFirstWithTrim
    } else {
        RebalanceMode::CashOnly
    };
    let req = RebalanceRequest {
        new_cash_krw,
        use_excess_cash: excess_cash,
        mode,
        ..Default::default()
    };

    println!(
        "=== PBai 2-Track 리밸런싱 시뮬레이션 ({}) ===",
        if mock { "MOCK" } else { "LIVE" }
    );
    for n in analytics.data_quality.notices() {
        println!("! 자료 품질: {n}");
    }
    let plan = match simulate_rebalance(&analytics, &ips, &req) {
        Ok(plan) => plan,
        Err(withheld) => {
            println!("{withheld}");
            println!("현금 사용 계획은 모든 현금 잔액이 확인될 때만 만듭니다. 저장하지 않았습니다.");
            return Ok(());
        }
    };
    println!("- 방식: {}", plan.mode.label_ko());
    println!(
        "- 신규 예산: {}원 | 초과현금 활용: {}원 | 축소 매도: {}원 | 총 배분 가능: {}원",
        fmt_num(plan.new_cash_krw),
        fmt_num(plan.excess_cash_deployed_krw),
        fmt_num(plan.total_trim_krw),
        fmt_num(plan.total_deployable_krw)
    );
    println!(
        "- Track A: {}% -> {}% (목표 {}%) | Track B: {}% -> {}% (목표 {}%) | 현금: {}% -> {}%",
        plan.before_track_a_pct,
        plan.after_track_a_pct,
        ips.target_track_a_pct,
        plan.before_track_b_pct,
        plan.after_track_b_pct,
        ips.target_track_b_pct,
        plan.before_cash_pct,
        plan.after_cash_pct
    );
    println!(
        "- L1 목표 괴리 합계: {}%p -> {}%p | 예상 총 수수료/환전비용: {}원 | 미배분 잔여: {}원",
        plan.drift_l1_before_pct,
        plan.drift_l1_after_pct,
        fmt_num(plan.estimated_total_fee_krw),
        fmt_num(plan.unallocated_cash_krw)
    );

    println!("\n[종목별 시뮬레이션 주문 제안 ({}건)]", plan.suggestions.len());
    for s in &plan.suggestions {
        println!(
            "  [{:<4}] {:<8} {:<22} | {:>7}주 | {}원 (수수료 {}원) | 비중 {}% -> {}% | {}",
            s.side.label_ko(),
            s.symbol,
            s.name,
            s.estimated_shares,
            fmt_num(s.suggested_krw),
            fmt_num(s.estimated_fee_krw),
            s.before_weight_pct,
            s.after_weight_pct,
            s.rationale
        );
    }
    if !plan.notes.is_empty() {
        println!("\n[참고 사항]");
        for n in &plan.notes {
            println!("  - {n}");
        }
    }

    if save {
        if plan.fx_source.is_fetched() {
            let id = store.save_rebalance_plan(&plan)?;
            println!("\n저장 완료: rebalance_plans id={}", &id.to_string()[..8]);
        } else {
            println!(
                "\n저장하지 않음: USD/KRW 환율이 {}이라 확정 계획으로 저장할 수 없습니다.",
                plan.fx_source.label_ko()
            );
        }
    }
    Ok(())
}

#[allow(clippy::too_many_arguments)]
async fn cmd_backtest(
    cfg: &AppConfig,
    schedule_arg: ScheduleArg,
    threshold: f64,
    capital: i64,
    dca: i64,
    count: usize,
    save: bool,
    mock: bool,
) -> Result<()> {
    let store = Storage::open(&cfg.storage.db_path)?;
    let overrides = store.list_asset_overrides()?;
    let ips = store.get_ips_policy()?;
    let provider = make_provider(cfg, mock)?;
    let snapshot = provider.fetch_portfolio_snapshot(&overrides).await?;
    let analytics = compute_analytics(&snapshot, &ips, None);
    // Target weights come from KRW-converted holdings, so only an estimated rate affects them;
    // missing cash does not change the relative weights (run_backtest renormalises).
    if analytics.data_quality.fx_estimated {
        eprintln!(
            "! 자료 품질: USD/KRW 환율이 {}입니다. 백테스트 목표 비중(달러 종목)은 추정 환율 기준입니다.",
            analytics.data_quality.fx_source.label_ko()
        );
    }

    let mut candles_map: BTreeMap<String, Vec<OhlcBar>> = BTreeMap::new();
    let mut weights: BTreeMap<String, Decimal> = BTreeMap::new();
    for h in &analytics.holdings {
        if h.portfolio_weight_pct > Decimal::ZERO {
            if let Ok(bars) = fetch_symbol_bars(&provider, &h.symbol, count).await {
                if bars.len() >= 2 {
                    candles_map.insert(h.symbol.clone(), bars);
                    weights.insert(h.symbol.clone(), h.portfolio_weight_pct);
                }
            }
        }
    }

    let schedule = match schedule_arg {
        ScheduleArg::BuyAndHold => RebalanceSchedule::BuyAndHold,
        ScheduleArg::Monthly => RebalanceSchedule::Monthly,
        ScheduleArg::Quarterly => RebalanceSchedule::Quarterly,
        ScheduleArg::Threshold => RebalanceSchedule::ThresholdPct(
            Decimal::from_f64_retain(threshold)
                .unwrap_or(dec!(5.0))
                .round_dp(1),
        ),
    };

    let base_cfg = BacktestConfig {
        initial_capital_krw: Decimal::from(capital.max(100_000)),
        monthly_contribution_krw: Decimal::from(dca.max(0)),
        target_weights_pct: weights,
        schedule,
        fee_bps: dec!(10),
        risk_free_rate_pct: dec!(3.5),
    };

    // Provenance travels with the result so a stored run is never mistaken for another source's
    // or for one built on a fetched rate.
    let selected = run_backtest(&base_cfg, &candles_map)
        .ok_or_else(|| anyhow!("공통 거래일이 부족하여 백테스트를 실행할 수 없습니다"))?
        .with_provenance(source_of(mock), analytics.data_quality.fx_source);
    let baseline = run_backtest(
        &BacktestConfig {
            schedule: RebalanceSchedule::BuyAndHold,
            ..base_cfg
        },
        &candles_map,
    );

    println!(
        "=== PBai 멀티자산 백테스트 Tear Sheet ({}, {} ~ {}, {}거래일) ===",
        if mock { "MOCK" } else { "LIVE" },
        selected.start_date,
        selected.end_date,
        selected.trading_days
    );
    let print_row = |label: &str, r: &pbai_core::BacktestResult| {
        println!(
            "  {:<26} | 최종 {}원 | 총수익 {:>6}% | CAGR {:>6}% | 변동성 {:>5}% | Sharpe {:>5} | MDD {:>6}% | 리밸 {}회 (수수료 {}원)",
            label,
            fmt_num(r.final_equity_krw),
            r.total_return_pct,
            r.cagr_pct,
            r.annualized_volatility_pct,
            r.sharpe_ratio,
            r.max_drawdown_pct,
            r.rebalance_count,
            fmt_num(r.total_fees_krw)
        );
    };
    print_row(&selected.schedule.label_ko(), &selected);
    if let Some(bnh) = &baseline {
        if selected.schedule != RebalanceSchedule::BuyAndHold {
            print_row("비교: Buy & Hold", bnh);
        }
    }

    if save {
        match selected.save_blocker() {
            None => {
                let id = store.save_backtest_run(&selected)?;
                println!("\n저장 완료: backtest_runs id={}", &id.to_string()[..8]);
            }
            Some(reason) => println!("\n저장하지 않음: {reason}"),
        }
    }
    Ok(())
}

async fn cmd_ask(cfg: &AppConfig, question: &str, mock: bool, dry_run: bool) -> Result<()> {
    let store = Storage::open(&cfg.storage.db_path)?;
    let overrides = store.list_asset_overrides()?;
    let ips = store.get_ips_policy()?;
    let provider = make_provider(cfg, mock)?;
    let snapshot = provider.fetch_portfolio_snapshot(&overrides).await?;
    let prior = store.latest_complete_snapshot(source_of(mock))?;
    let analytics = compute_analytics(&snapshot, &ips, prior.as_ref());

    let mut candles_map: BTreeMap<String, Vec<OhlcBar>> = BTreeMap::new();
    for h in &analytics.holdings {
        if let Ok(bars) = fetch_symbol_bars(&provider, &h.symbol, 60).await {
            if !bars.is_empty() {
                candles_map.insert(h.symbol.clone(), bars);
            }
        }
    }
    let quant = compute_portfolio_quant(&analytics, &candles_map, dec!(3.5));
    // Withheld (missing cash) plans are left out of the prompt instead of being sent as zeros.
    let rebalance = simulate_rebalance(
        &analytics,
        &ips,
        &RebalanceRequest {
            new_cash_krw: ips.monthly_contribution_krw,
            ..Default::default()
        },
    )
    .ok();

    let mut active_reports = Vec::new();
    for h in [
        StrategyHorizon::Quarterly,
        StrategyHorizon::Monthly,
        StrategyHorizon::Weekly,
        StrategyHorizon::Daily,
    ] {
        if let Some(rep) = store.latest_report_for_horizon(h)? {
            active_reports.push(rep);
        }
    }
    // Only a run of this source on a fetched rate; older runs without a source are "이전 기록".
    let latest_bt = store.latest_backtest_for_prompt(source_of(mock))?;

    let system_prompt = build_advisor_system_prompt(
        Some(&analytics),
        &ips,
        Some(&quant),
        rebalance.as_ref(),
        &active_reports,
        latest_bt.as_ref(),
    );

    if dry_run {
        println!(
            "=== PBai AI 어드바이저 Dry-Run ({}) ===",
            if mock { "MOCK" } else { "LIVE" }
        );
        println!("- 질의: {question}");
        println!(
            "- 시스템 컨텍스트 길이: {} chars (약 {} tokens 추정)",
            system_prompt.chars().count(),
            system_prompt.chars().count() / 4
        );
        println!(
            "- 포함 데이터: 2-Track 스냅샷({}종목), 퀀트({}거래일, Sharpe {}), Cash-First 리밸런싱({}), 활성 전략({}건), 백테스트({}건)",
            analytics.holdings.len(),
            quant.aligned_days,
            quant.sharpe_ratio,
            rebalance
                .as_ref()
                .map(|p| format!("{}건", p.suggestions.len()))
                .unwrap_or_else(|| "보류".to_string()),
            active_reports.len(),
            usize::from(latest_bt.is_some())
        );
        for n in analytics.data_quality.notices() {
            println!("- 자료 품질: {n}");
        }
        return Ok(());
    }

    let mut policy = store.get_agent_routing_policy()?;
    cfg.apply_agent_env_overrides(&mut policy);
    let profile = policy.profile_for(AgentRole::AdvisorChat);
    let claude = ClaudeClient::new(cfg.claude.clone())?;
    let history = vec![("user".to_string(), question.to_string())];

    println!("=== PBai AI 어드바이저 ({}) ===\n", profile.model_id);
    let (_, in_t, out_t) = claude
        .chat_streaming(&profile, &system_prompt, &history, |chunk| {
            print!("{chunk}");
            let _ = io::stdout().flush();
        })
        .await?;
    println!("\n\n(tokens: in={in_t}, out={out_t})");
    Ok(())
}

fn cmd_watchlist_list(cfg: &AppConfig) -> Result<()> {
    let store = Storage::open(&cfg.storage.db_path)?;
    let items = store.list_watchlist_items()?;
    println!("=== 관심종목 (Watchlist, {}건) ===", items.len());
    if items.is_empty() {
        println!("등록된 관심종목이 없습니다.");
        return Ok(());
    }
    for it in items {
        println!(
            "  {:<8} {:<24} | {:<18} | {}",
            it.symbol,
            it.name,
            it.track.label(),
            it.note.as_deref().unwrap_or("-")
        );
    }
    Ok(())
}

fn cmd_watchlist_add(
    cfg: &AppConfig,
    symbol: &str,
    name: &str,
    track: &str,
    note: Option<&str>,
) -> Result<()> {
    let store = Storage::open(&cfg.storage.db_path)?;
    let resolved_track = match track.trim().to_ascii_lowercase().as_str() {
        "b" | "usd" | "track_b" => Track::UsdDirectTrack,
        _ => Track::KrwTrack,
    };
    let item = WatchlistItem {
        symbol: symbol.trim().to_uppercase(),
        name: name.to_string(),
        track: resolved_track,
        note: note.map(|s| s.to_string()),
        added_at: Utc::now(),
    };
    store.upsert_watchlist_item(&item)?;
    println!(
        "관심종목 저장 완료: {} ({}) [{}]",
        item.symbol,
        item.name,
        item.track.label()
    );
    Ok(())
}

fn cmd_watchlist_remove(cfg: &AppConfig, symbol: &str) -> Result<()> {
    let store = Storage::open(&cfg.storage.db_path)?;
    if store.remove_watchlist_item(symbol)? {
        println!("관심종목 삭제 완료: {}", symbol.trim().to_uppercase());
    } else {
        println!("삭제할 관심종목을 찾지 못했습니다: {}", symbol.trim().to_uppercase());
    }
    Ok(())
}

fn print_analytics_dashboard(a: &PortfolioAnalytics, is_mock: bool) {
    print!("{}", render_analytics_dashboard(a, is_mock));
}

/// Formats an optional amount with its unit; a missing value prints as "빠짐", never as 0.
fn fmt_opt_amount(d: Option<Decimal>, unit: &str) -> String {
    match d {
        Some(v) if unit == "$" => format!("${}", fmt_num(v)),
        Some(v) => format!("{}{unit}", fmt_num(v)),
        None => "빠짐".to_string(),
    }
}

fn fmt_opt_pct(d: Option<Decimal>) -> String {
    d.map(|v| format!("{v}%")).unwrap_or_else(|| "빠짐".to_string())
}

/// Builds the portfolio dashboard text. Missing cash prints as "빠짐" and partial totals carry
/// an "불완전" tag; the same notices go to the AI prompts (`DataQuality::notices`).
fn render_analytics_dashboard(a: &PortfolioAnalytics, is_mock: bool) -> String {
    use std::fmt::Write as _;
    let mut out = String::new();
    let q = &a.data_quality;
    let mut partial = if q.totals_complete {
        String::new()
    } else {
        format!(
            " [불완전: {}]",
            q.cash_withheld_reason().unwrap_or_else(|| "현금 빠짐".to_string())
        )
    };
    if q.fx_estimated {
        partial.push_str(" [원화 환산 추정]");
    }

    let _ = writeln!(
        out,
        "=== PBai 2-Track 포트폴리오 현황 ({}) ===",
        if is_mock { "MOCK" } else { "LIVE" }
    );
    let notices = q.notices();
    if !notices.is_empty() {
        let _ = writeln!(out, "[자료 품질]");
        for n in &notices {
            let _ = writeln!(out, "  ! {n}");
        }
    }
    let fx_tag = if q.fx_estimated {
        format!(" [추정: {}]", q.fx_source.label_ko())
    } else {
        String::new()
    };
    let _ = writeln!(
        out,
        "계좌: {} | 기준시각: {} | USD/KRW: {}원{fx_tag}",
        a.account_no_masked,
        a.captured_at.format("%Y-%m-%d %H:%M UTC"),
        a.fx_usd_krw
    );
    let _ = writeln!(
        out,
        "총 자산: {}원 (${}){partial} | 총 평가손익: {}원 ({}%) | 총 현금: {} ({})",
        fmt_num(a.total_krw),
        fmt_num(a.total_usd_equivalent),
        fmt_num(a.total_profit_loss_krw),
        a.total_profit_loss_rate_pct,
        fmt_opt_amount(a.total_cash_krw, "원"),
        fmt_opt_pct(a.total_cash_pct)
    );

    let _ = writeln!(out, "\n[트랙별 배분 & 괴리율]{partial}");
    let _ = writeln!(
        out,
        "- {}: {}원 (현금 {}) | 현재 {}% (목표 {}%, 괴리 {}%p) | 손익 {}원 ({}%)",
        a.track_a.track.label(),
        fmt_num(a.track_a.total_krw),
        fmt_opt_amount(a.track_a.cash_krw, "원"),
        a.track_a.portfolio_weight_pct,
        a.track_a.target_weight_pct,
        a.track_a.drift_pct,
        fmt_num(a.track_a.profit_loss_krw),
        a.track_a.profit_loss_rate_pct
    );
    let _ = writeln!(
        out,
        "- {}: {}원 ({}) (현금 {}) | 현재 {}% (목표 {}%, 괴리 {}%p) | 손익 {}원 ({}%)",
        a.track_b.track.label(),
        fmt_num(a.track_b.total_krw),
        fmt_opt_amount(a.track_b.total_usd, "$"),
        fmt_opt_amount(a.track_b.cash_krw, "원"),
        a.track_b.portfolio_weight_pct,
        a.track_b.target_weight_pct,
        a.track_b.drift_pct,
        fmt_num(a.track_b.profit_loss_krw),
        a.track_b.profit_loss_rate_pct
    );

    let _ = writeln!(out, "\n[실질 기초자산 & 환노출 분해]{partial}");
    let _ = writeln!(
        out,
        "- 실질 지역 노출: 한국 {}% / 글로벌(미국 등) {}% / 현금 {}",
        a.geography_exposure.kr_underlying_pct,
        a.geography_exposure.global_underlying_pct,
        fmt_opt_pct(a.geography_exposure.cash_pct)
    );
    let _ = writeln!(
        out,
        "- 실질 통화 노출: 원화/환헤지(H) {}% / 달러환노출(직접+UH) {}%",
        a.currency_exposure.krw_effective_pct, a.currency_exposure.usd_fx_effective_pct
    );

    let _ = writeln!(out, "\n[보유 종목 ({}건)]{partial}", a.holdings.len());
    for h in &a.holdings {
        let _ = writeln!(
            out,
            "  {:<8} {:<24} | {:<14} | {:<20} | 비중 {:>5}% | 수익률 {:>6}% | 평가 {}원",
            h.symbol,
            h.name,
            h.asset_class.label(),
            h.fx_exposure.label(),
            h.portfolio_weight_pct,
            h.profit_loss_rate_pct,
            fmt_num(h.evaluation_krw)
        );
    }

    match &a.contribution_guidance {
        Some(g) => {
            let _ = writeln!(out, "\n[월 신규 자금 배분 참고 ({})]", g.fx_regime);
            let _ = writeln!(
                out,
                "- 월 적립금 {}원 -> Track A: {}원 / Track B: {}원",
                fmt_num(g.monthly_contribution_krw),
                fmt_num(g.suggested_track_a_krw),
                fmt_num(g.suggested_track_b_krw)
            );
            let _ = writeln!(out, "  사유: {}", g.rationale);
        }
        None => {
            let _ = writeln!(
                out,
                "\n[월 신규 자금 배분 참고]\n- 보류: {}",
                q.incomplete_reason().unwrap_or_else(|| "자료 불완전".to_string())
            );
        }
    }

    if !a.rule_warnings.is_empty() {
        let _ = writeln!(out, "\n[정량 룰 경고]");
        for w in &a.rule_warnings {
            let _ = writeln!(out, "  ! {w}");
        }
    }
    out
}

/// Why `analyze` stops before calling a model, listing each missing or estimated input.
fn incomplete_strategy_message(quality: &pbai_core::DataQuality) -> String {
    let mut msg = String::from(
        "자료가 불완전하여 전략 분석을 중단했습니다 (모델 호출 없음, 리포트 저장 없음):",
    );
    for n in quality.notices() {
        msg.push_str(&format!("\n  - {n}"));
    }
    msg.push_str("\n  --dry-run으로 프롬프트 구성은 확인할 수 있습니다.");
    msg
}

fn print_saved_report_summary(report: &StrategyReport) {
    println!("=== 리포트 저장 완료 ===");
    println!(
        "- 리포트 ID: {} | 주기: {} ({}) | 토큰: in={}, out={}",
        &report.id.to_string()[..8],
        report.horizon.label_ko(),
        report.period_key,
        report.input_tokens,
        report.output_tokens
    );
    println!("- 생성된 액션 체크리스트 ({}건):", report.actions.len());
    for a in &report.actions {
        println!(
            "  * [{}] {} {} | {}",
            &a.id.to_string()[..8],
            a.action_kind.as_str(),
            a.symbol.as_deref().unwrap_or("-"),
            a.rationale
        );
    }
}

fn fmt_num(d: Decimal) -> String {
    let rounded = d.round_dp(0);
    let s = rounded.to_string();
    let (sign, digits) = if let Some(rest) = s.strip_prefix('-') {
        ("-", rest)
    } else {
        ("", s.as_str())
    };
    let mut out = String::new();
    for (idx, ch) in digits.chars().rev().enumerate() {
        if idx > 0 && idx % 3 == 0 {
            out.push(',');
        }
        out.push(ch);
    }
    let formatted: String = out.chars().rev().collect();
    format!("{sign}{formatted}")
}

#[cfg(test)]
mod tests {
    use pbai_core::{Currency, IpsPolicy};

    use super::*;

    /// Mock snapshot -> save -> reload -> analytics -> dashboard text, all offline.
    async fn dashboard_after_reload(client: MockTossClient) -> (String, pbai_core::PortfolioSnapshot) {
        let store = Storage::open_in_memory().unwrap();
        let snapshot = client.fetch_portfolio_snapshot(&[]).await.unwrap();
        store.save_snapshot(&snapshot).unwrap();
        let reloaded = store.list_snapshots(1).unwrap().remove(0);
        assert_eq!(reloaded.id, snapshot.id);
        let analytics = compute_analytics(&reloaded, &IpsPolicy::default(), None);
        (render_analytics_dashboard(&analytics, true), reloaded)
    }

    #[tokio::test]
    async fn failed_cash_lookup_prints_missing_after_save_and_reload() {
        let (text, reloaded) =
            dashboard_after_reload(MockTossClient::default().with_cash_lookup_failure(Currency::Usd))
                .await;
        assert_eq!(reloaded.cash_for(Currency::Usd), None);
        assert!(text.contains("USD 매수 가능 금액 조회 실패: 빠짐"), "{text}");
        assert!(text.contains("총 현금: 빠짐 (빠짐)"), "{text}");
        assert!(text.contains("(현금 빠짐)"), "{text}");
        assert!(text.contains("[불완전: USD 현금 빠짐]"), "{text}");
        assert!(text.contains("- 보류: USD 현금 빠짐"), "{text}");
    }

    #[tokio::test]
    async fn real_zero_cash_prints_zero() {
        let (text, reloaded) = dashboard_after_reload(
            MockTossClient::default()
                .with_cash(Currency::Usd, Decimal::ZERO)
                .with_cash(Currency::Krw, Decimal::ZERO),
        )
        .await;
        assert_eq!(reloaded.cash_for(Currency::Usd), Some(Decimal::ZERO));
        assert!(text.contains("총 현금: 0원 (0%)"), "{text}");
        assert!(!text.contains("빠짐"), "{text}");
        assert!(!text.contains("불완전"), "{text}");
    }

    #[tokio::test]
    async fn fallback_fx_is_marked_after_save_and_reload() {
        let (text, reloaded) =
            dashboard_after_reload(MockTossClient::default().with_fx_lookup_failure()).await;
        assert_eq!(reloaded.fx_source, pbai_core::FxSource::ConfigFallback);
        assert!(text.contains("USD/KRW: 1415.50원 [추정: 대체값(기본 환율)]"), "{text}");
        assert!(text.contains("[원화 환산 추정]"), "{text}");
        assert!(text.contains("- 보류: USD/KRW 추정 환율"), "{text}");
        let msg = incomplete_strategy_message(
            &compute_analytics(&reloaded, &IpsPolicy::default(), None).data_quality,
        );
        assert!(msg.contains("USD/KRW 환율이 대체값"), "{msg}");
    }

    #[tokio::test]
    async fn fetched_fx_has_no_estimate_mark() {
        let (text, reloaded) = dashboard_after_reload(MockTossClient::default()).await;
        assert_eq!(reloaded.fx_source, pbai_core::FxSource::Fetched);
        assert!(!text.contains("추정"), "{text}");
    }

    /// Runs the same steps as `cmd_backtest` on the mock provider (no network).
    async fn mock_backtest(client: MockTossClient) -> pbai_core::BacktestResult {
        let snapshot = client.fetch_portfolio_snapshot(&[]).await.unwrap();
        let analytics = compute_analytics(&snapshot, &IpsPolicy::default(), None);
        let provider: Arc<dyn TossDataProvider> = Arc::new(client);
        let mut candles = BTreeMap::new();
        let mut weights = BTreeMap::new();
        for h in analytics.holdings.iter().take(2) {
            candles.insert(
                h.symbol.clone(),
                fetch_symbol_bars(&provider, &h.symbol, 60).await.unwrap(),
            );
            weights.insert(h.symbol.clone(), h.portfolio_weight_pct);
        }
        run_backtest(
            &BacktestConfig {
                initial_capital_krw: dec!(10_000_000),
                monthly_contribution_krw: Decimal::ZERO,
                target_weights_pct: weights,
                schedule: RebalanceSchedule::Monthly,
                fee_bps: dec!(10),
                risk_free_rate_pct: dec!(3.5),
            },
            &candles,
        )
        .unwrap()
        .with_provenance(source_of(true), analytics.data_quality.fx_source)
    }

    #[tokio::test]
    async fn backtest_on_fallback_fx_is_not_saved_and_only_matching_runs_reach_the_prompt() {
        let store = Storage::open_in_memory().unwrap();
        let estimated = mock_backtest(MockTossClient::default().with_fx_lookup_failure()).await;
        assert!(estimated.save_blocker().is_some());
        assert!(store.save_backtest_run(&estimated).is_err());

        let fetched = mock_backtest(MockTossClient::default()).await;
        assert!(fetched.save_blocker().is_none());
        store.save_backtest_run(&fetched).unwrap();

        let ips = IpsPolicy::default();
        let marker = "[최근 저장된 백테스트";
        let for_mock = store.latest_backtest_for_prompt(source_of(true)).unwrap();
        let prompt = build_advisor_system_prompt(None, &ips, None, None, &[], for_mock.as_ref());
        assert!(prompt.contains(marker));

        let for_live = store.latest_backtest_for_prompt(source_of(false)).unwrap();
        assert!(for_live.is_none(), "a MOCK run must not reach a LIVE prompt");
        let prompt = build_advisor_system_prompt(None, &ips, None, None, &[], for_live.as_ref());
        assert!(!prompt.contains(marker));
    }

    #[tokio::test]
    async fn live_comparison_base_ignores_mock_rows() {
        let store = Storage::open_in_memory().unwrap();
        let mock = MockTossClient::default().fetch_portfolio_snapshot(&[]).await.unwrap();
        store.save_snapshot(&mock).unwrap();
        assert!(store
            .latest_complete_snapshot(source_of(false))
            .unwrap()
            .is_none());
        assert_eq!(
            store
                .latest_complete_snapshot(source_of(true))
                .unwrap()
                .unwrap()
                .id,
            mock.id
        );
    }

    #[tokio::test]
    async fn analyze_stop_message_names_each_problem_and_dry_run() {
        let snapshot = MockTossClient::default()
            .with_cash_lookup_failure(Currency::Krw)
            .with_cash_lookup_failure(Currency::Usd)
            .fetch_portfolio_snapshot(&[])
            .await
            .unwrap();
        let analytics = compute_analytics(&snapshot, &IpsPolicy::default(), None);
        let msg = incomplete_strategy_message(&analytics.data_quality);
        assert!(msg.contains("KRW 매수 가능 금액 조회 실패"));
        assert!(msg.contains("USD 매수 가능 금액 조회 실패"));
        assert!(msg.contains("--dry-run"));
    }
}
