use std::io::{self, Write};
use std::sync::Arc;

use anyhow::Result;
use clap::{Parser, Subcommand, ValueEnum};
use pbai_claude::{AnalysisContext, ClaudeClient};
use pbai_core::{
    compute_analytics, ActionStatus, AppConfig, PortfolioAnalytics, StrategyHorizon,
    StrategyReport,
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
}

#[derive(Subcommand)]
enum IpsCommands {
    /// 현재 저장된 투자정책서(IPS)를 표시합니다.
    Show,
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

async fn cmd_portfolio(cfg: &AppConfig, mock: bool) -> Result<()> {
    let store = Storage::open(&cfg.storage.db_path)?;
    let overrides = store.list_asset_overrides()?;
    let ips = store.get_ips_policy()?;
    let prior = store.latest_snapshot()?;

    let provider = make_provider(cfg, mock)?;
    let snapshot = provider.fetch_portfolio_snapshot(&overrides).await?;
    store.save_snapshot(&snapshot)?;

    let analytics = compute_analytics(&snapshot, &ips, prior.as_ref());
    print_analytics_dashboard(&analytics, mock);
    Ok(())
}

async fn cmd_analyze(
    cfg: &AppConfig,
    horizon: StrategyHorizon,
    mock: bool,
    note: Option<String>,
) -> Result<()> {
    let mut store = Storage::open(&cfg.storage.db_path)?;
    let overrides = store.list_asset_overrides()?;
    let ips = store.get_ips_policy()?;
    let prior = store.latest_snapshot()?;

    let provider = make_provider(cfg, mock)?;
    let snapshot = provider.fetch_portfolio_snapshot(&overrides).await?;
    store.save_snapshot(&snapshot)?;

    let analytics = compute_analytics(&snapshot, &ips, prior.as_ref());

    let mut upper_reports = Vec::new();
    for upper_h in horizon.upper_horizons() {
        if let Some(rep) = store.latest_report_for_horizon(upper_h)? {
            upper_reports.push(rep);
        }
    }
    let latest_same = store.latest_report_for_horizon(horizon)?;

    let ctx = AnalysisContext {
        horizon,
        analytics: analytics.clone(),
        ips,
        upper_reports,
        latest_same_horizon_report: latest_same,
        user_note: note,
    };

    let claude = ClaudeClient::new(cfg.claude.clone())?;
    println!(
        "=== {} 분석 시작 (모델: {}) ===\n",
        horizon.label_ko(),
        claude.model_for(horizon)
    );

    let report = claude
        .analyze_streaming(&ctx, |chunk| {
            print!("{chunk}");
            let _ = io::stdout().flush();
        })
        .await?;

    println!("\n");
    store.save_strategy_report(&report)?;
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
