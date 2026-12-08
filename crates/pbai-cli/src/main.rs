use std::io::{self, Write};
use std::sync::Arc;

use anyhow::{anyhow, Result};
use clap::{Parser, Subcommand, ValueEnum};
use pbai_claude::{AnalysisContext, ClaudeClient, OpenAiSubagentClient};
use pbai_core::{
    compute_analytics, compute_technicals, ActionStatus, AgentPreset, AgentRole,
    AgentRoutingPolicy, AppConfig, EffortLevel, OhlcBar, PipelineKind, PortfolioAnalytics,
    ProcessTracker, ProgressHook, ProgressSnapshot, StrategyHorizon, StrategyReport,
};
use pbai_storage::Storage;
use pbai_toss::{LiveTossClient, MockTossClient, TossDataProvider};
use rust_decimal::Decimal;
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
        } => cmd_analyze(&cfg, horizon.into(), mock, note).await?,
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
        "- OpenAI GPT (서브에이전트) 키: {} (기본 모델: {})",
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
    let prior = store.latest_snapshot()?;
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
) -> Result<()> {
    let hook: Arc<dyn ProgressHook> = Arc::new(TerminalProgressHook);
    let mut tracker = ProcessTracker::new(
        PipelineKind::StrategyAnalysis,
        format!("{} 전략 파이프라인", horizon.label_ko()),
        &[
            ("fetch", "계좌 스냅샷 조회"),
            ("analytics", "2-Track 정량 계산"),
            ("context", "상위 전략·IPS 로드"),
            ("subagent", "GPT 서브에이전트 사전 점검"),
            ("claude", "Claude 메인 전략 스트리밍"),
            ("save", "SQLite 리포트 저장"),
        ],
        hook,
    );

    let mut store = Storage::open(&cfg.storage.db_path)?;
    let overrides = store.list_asset_overrides()?;
    let ips = store.get_ips_policy()?;
    let prior = store.latest_snapshot()?;

    tracker.start_stage(0, Some(if mock { "MOCK" } else { "LIVE" }.to_string()));
    let provider = make_provider(cfg, mock)?;
    let snapshot = match provider.fetch_portfolio_snapshot(&overrides).await {
        Ok(s) => s,
        Err(e) => {
            tracker.fail_stage(0, e.to_string());
            return Err(e.into());
        }
    };
    store.save_snapshot(&snapshot)?;
    tracker.complete_stage(0, None);

    tracker.start_stage(1, None);
    let analytics = compute_analytics(&snapshot, &ips, prior.as_ref());
    tracker.complete_stage(1, None);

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

    let subagent_brief = if cfg.openai.is_configured() {
        tracker.start_stage(
            3,
            Some(format!("모델: {}", subagent_profile.model_id)),
        );
        match OpenAiSubagentClient::new(cfg.openai.clone()) {
            Ok(sub_client) => {
                match sub_client
                    .run_preanalysis_brief(&subagent_profile, &analytics, &ips, horizon)
                    .await
                {
                    Ok((brief, in_t, out_t)) => {
                        tracker.complete_stage(3, Some(format!("tokens {in_t}/{out_t}")));
                        Some(brief)
                    }
                    Err(e) => {
                        tracker.skip_stage(3, format!("서브에이전트 생략: {e}"));
                        None
                    }
                }
            }
            Err(e) => {
                tracker.skip_stage(3, format!("서브에이전트 초기화 실패: {e}"));
                None
            }
        }
    } else {
        tracker.skip_stage(3, "OPENAI_API_KEY 미설정 (건너뜀)");
        None
    };

    let ctx = AnalysisContext {
        horizon,
        analytics: analytics.clone(),
        ips,
        upper_reports,
        latest_same_horizon_report: latest_same,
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
            "\n=== 사용 가능한 OpenAI GPT 서브에이전트 모델 ({}건, Claude/Gemini 제외) ===",
            gpt_models.len()
        );
        for m in gpt_models {
            println!("- {:<34} | {}", m.id, m.display_name);
        }
    } else {
        println!("\n(OPENAI_API_KEY 미설정 — 서브에이전트 기본 후보 GPT 모델 사용)");
    }
    Ok(())
}

fn cmd_agents_show(cfg: &AppConfig) -> Result<()> {
    let store = Storage::open(&cfg.storage.db_path)?;
    let mut policy = store.get_agent_routing_policy()?;
    cfg.apply_agent_env_overrides(&mut policy);

    println!("=== 멀티 에이전트 라우팅 정책 (Claude 메인 + GPT 서브에이전트) ===");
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

async fn cmd_candles(cfg: &AppConfig, symbol: &str, count: usize, mock: bool) -> Result<()> {
    let provider = make_provider(cfg, mock)?;
    let mut dtos = provider.get_candles(symbol, count).await?;
    dtos.reverse();
    let bars: Vec<OhlcBar> = dtos
        .iter()
        .map(|d| OhlcBar {
            timestamp: d.timestamp.clone(),
            open: d.open_price,
            high: d.high_price,
            low: d.low_price,
            close: d.close_price,
            volume: d.volume.unwrap_or(Decimal::ZERO),
        })
        .collect();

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

fn print_analytics_dashboard(a: &PortfolioAnalytics, is_mock: bool) {
    println!(
        "=== PBai 2-Track 포트폴리오 현황 ({}) ===",
        if is_mock { "MOCK" } else { "LIVE" }
    );
    println!(
        "계좌: {} | 기준시각: {} | USD/KRW: {}원",
        a.account_no_masked,
        a.captured_at.format("%Y-%m-%d %H:%M UTC"),
        a.fx_usd_krw
    );
    println!(
        "총 자산: {}원 (${}) | 총 평가손익: {}원 ({}%) | 총 현금: {}원 ({}%)",
        fmt_num(a.total_krw),
        fmt_num(a.total_usd_equivalent),
        fmt_num(a.total_profit_loss_krw),
        a.total_profit_loss_rate_pct,
        fmt_num(a.total_cash_krw),
        a.total_cash_pct
    );

    println!("\n[트랙별 배분 & 괴리율]");
    println!(
        "- {}: {}원 | 현재 {}% (목표 {}%, 괴리 {}%p) | 손익 {}원 ({}%)",
        a.track_a.track.label(),
        fmt_num(a.track_a.total_krw),
        a.track_a.portfolio_weight_pct,
        a.track_a.target_weight_pct,
        a.track_a.drift_pct,
        fmt_num(a.track_a.profit_loss_krw),
        a.track_a.profit_loss_rate_pct
    );
    println!(
        "- {}: {}원 (${}) | 현재 {}% (목표 {}%, 괴리 {}%p) | 손익 {}원 ({}%)",
        a.track_b.track.label(),
        fmt_num(a.track_b.total_krw),
        fmt_num(a.track_b.total_usd.unwrap_or_default()),
        a.track_b.portfolio_weight_pct,
        a.track_b.target_weight_pct,
        a.track_b.drift_pct,
        fmt_num(a.track_b.profit_loss_krw),
        a.track_b.profit_loss_rate_pct
    );

    println!("\n[실질 기초자산 & 환노출 분해]");
    println!(
        "- 실질 지역 노출: 한국 {}% / 글로벌(미국 등) {}% / 현금 {}%",
        a.geography_exposure.kr_underlying_pct,
        a.geography_exposure.global_underlying_pct,
        a.geography_exposure.cash_pct
    );
    println!(
        "- 실질 통화 노출: 원화/환헤지(H) {}% / 달러환노출(직접+UH) {}%",
        a.currency_exposure.krw_effective_pct, a.currency_exposure.usd_fx_effective_pct
    );

    println!("\n[보유 종목 ({}건)]", a.holdings.len());
    for h in &a.holdings {
        println!(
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

    println!("\n[월 신규 자금 배분 참고 ({})]", a.contribution_guidance.fx_regime);
    println!(
        "- 월 적립금 {}원 -> Track A: {}원 / Track B: {}원",
        fmt_num(a.contribution_guidance.monthly_contribution_krw),
        fmt_num(a.contribution_guidance.suggested_track_a_krw),
        fmt_num(a.contribution_guidance.suggested_track_b_krw)
    );
    println!("  사유: {}", a.contribution_guidance.rationale);

    if !a.rule_warnings.is_empty() {
        println!("\n[정량 룰 경고]");
        for w in &a.rule_warnings {
            println!("  ! {w}");
        }
    }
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
