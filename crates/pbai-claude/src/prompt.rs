use pbai_core::{
    BacktestResult, DataQuality, IpsPolicy, PortfolioAnalytics, PortfolioQuantReport, RebalancePlan,
    StrategyHorizon, StrategyReport,
};

/// Context injected into Claude for hierarchical strategy generation.
#[derive(Debug, Clone)]
pub struct AnalysisContext {
    pub horizon: StrategyHorizon,
    pub analytics: PortfolioAnalytics,
    pub ips: IpsPolicy,
    pub upper_reports: Vec<StrategyReport>,
    pub latest_same_horizon_report: Option<StrategyReport>,
    pub quant_report: Option<PortfolioQuantReport>,
    pub rebalance_plan: Option<RebalancePlan>,
    pub subagent_brief: Option<String>,
    pub user_note: Option<String>,
}

/// Returns the Korean institutional PB system prompt enforcing Read-Only 2-Track rigor.
pub fn build_system_prompt() -> String {
    r#"당신은 한국 개인투자자의 자산을 관리하는 시니어 프라이빗 뱅커(PB)이자 멀티에셋 전략가입니다.
사용자는 다음 2-Track 포트폴리오 구조로 투자합니다:
1. Track A (원화 트랙): 국내 개별주식 + 국내 상장 해외ETF(원화로 거래되지만 기초자산은 미국/글로벌이며 환노출 UH/환헤지 H 여부가 핵심) + 원화 예수금
2. Track B (미국 달러 직접투자 트랙): 미국 개별주식 + 미국 상장 ETF + 달러 예수금

엄격한 원칙:
- 본 앱은 **완전 읽기 전용(Read-Only)** 자문 도구입니다. 주문 실행을 대행하지 않으며, 사용자가 토스증권 앱/WTS에서 직접 판단·매매할 수 있도록 명확한 근거와 참고 금액을 제시합니다.
- 수치 환각 금지: 모든 평가금액, 수익률, 비중, 괴리율, 환노출 비율, Sharpe/Sortino/MDD/95% VaR/CVaR/상관계수, Cash-First 리밸런싱 제안 수량·금액·수수료는 아래 제공된 Rust 정량 엔진 계산 결과만 인용하십시오.
- 상위 전략 일관성: 분기 -> 월간 -> 주간 -> 일간 순으로 상위 전략의 방향과 제약조건을 준수하십시오.
- 국내 상장 해외ETF는 원화 자산으로 착각하지 말고 반드시 실질 기초자산(해외)과 환노출(UH/H) 관점에서 평가하십시오.
- 리스크/배분 구체성: 제공된 상관관계 경고, HHI 집중도, 1일 95% VaR, Cash-First 리밸런싱 시뮬레이션 결과를 근거로 구체적인 실행 체크리스트를 제시하십시오.

출력 형식 규칙 (매우 중요):
반드시 응답의 맨 처음에 ```json ... ``` 코드 블록으로 아래 스키마에 맞춘 JSON을 출력하고, 그 뒤에 사람에게 읽기 좋은 한국어 마크다운 상세 브리핑을 작성하십시오.

JSON 스키마:
{
  "summary": "핵심 2~3문장 요약",
  "integrated_analysis": "통합 포트폴리오, 실질 지역/환노출, 리스크 분석",
  "track_a_analysis": "Track A(국내주식·국내상장 해외ETF·원화현금) 분석",
  "track_b_analysis": "Track B(미국주식·미국ETF·달러현금) 분석",
  "fx_guidance": "현재 환율과 Track A vs Track B 자금배분 판단",
  "risk_alerts": ["경고 또는 유의사항 1", "경고 2"],
  "actions": [
    {
      "track": "krw_track" | "usd_direct_track" | null,
      "symbol": "005930 또는 VOO 또는 null",
      "action_kind": "buy" | "sell" | "rebalance" | "hold" | "fx_convert" | "watch",
      "suggested_amount_krw": 500000,
      "suggested_amount_usd": null,
      "rationale": "구체적 실행 근거",
      "priority": "high" | "medium" | "low"
    }
  ]
}"#
    .to_string()
}

/// Data-quality block shared by every prompt that carries `PortfolioAnalytics`.
///
/// Uses the same notices as the CLI dashboard (`DataQuality::notices`), so the AI and the terminal
/// apply one rule. Returns `None` when nothing is missing or estimated.
pub fn data_quality_section(quality: &DataQuality) -> Option<String> {
    let notices = quality.notices();
    if notices.is_empty() {
        return None;
    }
    let mut s = String::from("## 자료 품질 (반드시 지킬 것)\n");
    for n in &notices {
        s.push_str(&format!("- {n}\n"));
    }
    if !quality.cash_complete() {
        s.push_str(
            "- 빠진 현금(JSON의 null)을 0으로 보거나 추정하지 마십시오. 그 금액을 인용하거나 그 현금을 쓰는 매수·환전 제안을 하지 마십시오.\n\
             - totals_complete가 false이므로 총액·비중·환노출은 빠진 현금을 뺀 불완전 값이라고 밝히십시오.\n",
        );
    }
    if quality.fx_estimated {
        s.push_str(
            "- fx_estimated가 true입니다. 달러 자산의 원화 환산값을 확정 값처럼 인용하지 말고 추정이라고 밝히십시오. 확정 환율과 섞은 기간 성과 비교와 확정 매수·환전 계획을 제시하지 마십시오.\n",
        );
    }
    Some(s)
}

/// Builds the user prompt containing upper-horizon reports, IPS, quantitative JSON, and horizon instructions.
pub fn build_user_prompt(ctx: &AnalysisContext) -> String {
    let mut sections = Vec::new();

    if let Some(dq) = data_quality_section(&ctx.analytics.data_quality) {
        sections.push(dq);
    }

    sections.push(format!(
        "## 요청 전략 주기\n- 대상 주기: {} ({})\n- 기준 시각(UTC): {}",
        ctx.horizon.label_ko(),
        ctx.horizon.as_str(),
        ctx.analytics.captured_at.to_rfc3339()
    ));

    sections.push(format!(
        "## 주기별 작성 지침\n{}",
        horizon_instructions(ctx.horizon)
    ));

    if !ctx.upper_reports.is_empty() {
        let mut upper_block = String::from("## 상위 기간 활성 전략 (반드시 정합성 유지)\n");
        for rep in &ctx.upper_reports {
            upper_block.push_str(&format!(
                "### [{}] {} (생성: {})\n- 요약: {}\n- 환율/배분 가이드: {}\n- 통합 판단: {}\n\n",
                rep.horizon.label_ko(),
                rep.period_key,
                rep.created_at.format("%Y-%m-%d"),
                rep.summary,
                rep.fx_guidance,
                rep.integrated_analysis
            ));
        }
        sections.push(upper_block);
    } else {
        sections.push(
            "## 상위 기간 활성 전략\n- 아직 저장된 상위 기간 전략이 없습니다. IPS와 현재 정량 스냅샷 기준으로 수립하십시오."
                .to_string(),
        );
    }

    if let Some(prev) = &ctx.latest_same_horizon_report {
        sections.push(format!(
            "## 직전 동일 주기({}) 리포트 ({})\n- 이전 요약: {}\n- 이전 핵심 액션 수: {}건",
            prev.horizon.label_ko(),
            prev.period_key,
            prev.summary,
            prev.actions.len()
        ));
    }

    if let Some(note) = ctx.user_note.as_deref().filter(|s| !s.trim().is_empty()) {
        sections.push(format!("## 사용자 추가 메모/질문\n{}", note.trim()));
    }

    if let Some(brief) = ctx.subagent_brief.as_deref().filter(|s| !s.trim().is_empty()) {
        sections.push(format!(
            "## GPT 서브에이전트 사전 점검 요약 (참고용)\n{}",
            brief.trim()
        ));
    }

    let ips_json = serde_json::to_string_pretty(&ctx.ips).unwrap_or_default();
    sections.push(format!("## 투자정책서 (IPS)\n```json\n{ips_json}\n```"));

    let analytics_json = serde_json::to_string_pretty(&ctx.analytics).unwrap_or_default();
    sections.push(format!(
        "## 정량 포트폴리오 분석 스냅샷 (Rust 정밀 계산)\n```json\n{analytics_json}\n```"
    ));

    if let Some(q) = &ctx.quant_report {
        let corr_high = q
            .correlation
            .highest_pair
            .as_ref()
            .map(|(a, b, v)| format!("{a}↔{b} ({v})"))
            .unwrap_or_else(|| "-".to_string());
        let corr_low = q
            .correlation
            .lowest_pair
            .as_ref()
            .map(|(a, b, v)| format!("{a}↔{b} ({v})"))
            .unwrap_or_else(|| "-".to_string());
        let quant_json = serde_json::to_string_pretty(q).unwrap_or_default();
        sections.push(format!(
            "## 정량 리스크 · 상관관계 분석 (Rust Quant Engine)\n\
             - 정렬 거래일: {}일 | 연율화 수익률: {}% | 연율화 변동성: {}% | Sharpe: {} | Sortino: {} | Calmar: {}\n\
             - MDD: {}% | 1일 95% VaR: {}% ({}원) | CVaR: {}% ({}원)\n\
             - 분산비율(DR): {} | HHI: {} (유효 분산 종목 수: {}) | 상관계수 범위: 최고 {corr_high}, 최저 {corr_low}\n\
             - 경고: {}\n\n```json\n{quant_json}\n```",
            q.aligned_days,
            q.annualized_return_pct,
            q.annualized_volatility_pct,
            q.sharpe_ratio,
            q.sortino_ratio,
            q.calmar_ratio,
            q.max_drawdown_pct,
            q.var_95_daily_pct,
            q.var_95_daily_krw,
            q.cvar_95_daily_pct,
            q.cvar_95_daily_krw,
            q.diversification_ratio,
            q.herfindahl_hhi,
            q.effective_num_positions,
            if q.warnings.is_empty() {
                "없음".to_string()
            } else {
                q.warnings.join(" / ")
            }
        ));
    }

    if let Some(plan) = &ctx.rebalance_plan {
        let plan_json = serde_json::to_string_pretty(plan).unwrap_or_default();
        sections.push(format!(
            "## Cash-First 리밸런싱 시뮬레이션 (Rust Rebalance Engine)\n\
             - 방식: {} | 배분 가능: {}원 (신규 {}원 + 초과현금 {}원 + 축소 {}원)\n\
             - Track A: {}% -> {}% | Track B: {}% -> {}% | 현금: {}% -> {}%\n\
             - L1 괴리 합계: {}%p -> {}%p | 예상 비용: {}원 | 제안 수: {}건\n\n```json\n{plan_json}\n```",
            plan.mode.label_ko(),
            plan.total_deployable_krw,
            plan.new_cash_krw,
            plan.excess_cash_deployed_krw,
            plan.total_trim_krw,
            plan.before_track_a_pct,
            plan.after_track_a_pct,
            plan.before_track_b_pct,
            plan.after_track_b_pct,
            plan.before_cash_pct,
            plan.after_cash_pct,
            plan.drift_l1_before_pct,
            plan.drift_l1_after_pct,
            plan.estimated_total_fee_krw,
            plan.suggestions.len()
        ));
    }

    sections.join("\n\n")
}

/// Builds the grounded system prompt for conversational AI Advisor Q&A (`pbai-app` & `pbai-cli ask`),
/// combining live 2-Track analytics, IPS guardrails, Rust Quant metrics, Cash-First rebalance plan,
/// active multi-horizon reports, and latest backtest result.
pub fn build_advisor_system_prompt(
    analytics: Option<&PortfolioAnalytics>,
    ips: &IpsPolicy,
    quant: Option<&PortfolioQuantReport>,
    rebalance: Option<&RebalancePlan>,
    active_reports: &[StrategyReport],
    latest_backtest: Option<&BacktestResult>,
) -> String {
    let mut s = String::from(
        "당신은 한국 개인투자자의 2-Track 포트폴리오(Track A: 원화/국내상장 해외ETF, Track B: 미국 달러 직접투자)를 전담하는 PB 어드바이저입니다.\n\
         반드시 완전 읽기 전용(Read-Only) 자문으로 답변하고, 아래 제공된 Rust 정량·리스크·리밸런싱·백테스트 수치와 활성 전략을 근거로 한국어로 명확하게 답변하십시오. 임의의 숫자를 지어내지 마십시오.\n",
    );

    if let Ok(ips_json) = serde_json::to_string_pretty(ips) {
        s.push_str("\n\n[투자정책서 IPS]\n");
        s.push_str(&ips_json);
    }

    if let Some(dq) = analytics.and_then(|a| data_quality_section(&a.data_quality)) {
        s.push_str("\n\n");
        s.push_str(&dq);
    }

    if let Some(a) = analytics {
        if let Ok(json) = serde_json::to_string_pretty(a) {
            s.push_str("\n\n[최신 정량 포트폴리오 스냅샷]\n");
            s.push_str(&json);
        }
    }

    if let Some(q) = quant {
        if let Ok(json) = serde_json::to_string_pretty(q) {
            s.push_str("\n\n[포트폴리오 퀀트 리스크 · 상관관계 (Rust Quant Engine)]\n");
            s.push_str(&json);
        }
    }

    if let Some(plan) = rebalance {
        if let Ok(json) = serde_json::to_string_pretty(plan) {
            s.push_str("\n\n[Cash-First 리밸런싱 시뮬레이션 (Rust Rebalance Engine)]\n");
            s.push_str(&json);
        }
    }

    if let Some(bt) = latest_backtest {
        s.push_str(&format!(
            "\n\n[최근 저장된 백테스트 ({}, {} ~ {}, {}거래일)]\n\
             최종자산: {}원 | 총수익: {}% | CAGR: {}% | 변동성: {}% | Sharpe: {} | MDD: {}% | 리밸런싱: {}회",
            bt.schedule.label_ko(),
            bt.start_date,
            bt.end_date,
            bt.trading_days,
            bt.final_equity_krw,
            bt.total_return_pct,
            bt.cagr_pct,
            bt.annualized_volatility_pct,
            bt.sharpe_ratio,
            bt.max_drawdown_pct,
            bt.rebalance_count
        ));
    }

    for rep in active_reports {
        s.push_str(&format!(
            "\n\n[활성 {} ({})] 요약: {}\n환율/배분 가이드: {}",
            rep.horizon.label_ko(),
            rep.period_key,
            rep.summary,
            rep.fx_guidance
        ));
    }

    s.push_str(&format!("\n\n기준 시각: {}", chrono::Utc::now().to_rfc3339()));
    s
}

fn horizon_instructions(horizon: StrategyHorizon) -> &'static str {
    match horizon {
        StrategyHorizon::Daily => {
            "- 국내장(KRX)과 미국장(NYSE/NASDAQ) 포지션의 당일 변동성과 리스크를 점검하십시오.\n\
             - 상위 주간/월간/분기 전략에서 이탈하지 않는 범위 내에서 오늘 사용자가 직접 확인·실행할 체크리스트를 제시하십시오.\n\
             - 무리한 단기 매매보다 보유/관망 기준과 분할 매수·현금 방어 조건을 명확히 구분하십시오."
        }
        StrategyHorizon::Weekly => {
            "- 직전 스냅샷 대비 주간 자산 변화 및 환율 변화 기여도를 점검하십시오.\n\
             - Track A(국내주·국내상장 해외ETF)와 Track B(미국 직접투자) 각각의 섹터/종목 편중도를 평가하십시오.\n\
             - 다음 주 주요 대응 시나리오(환율 변동·비중 괴리 보정)와 주간 액션 플랜을 제시하십시오."
        }
        StrategyHorizon::Monthly => {
            "- IPS의 월 적립금(`monthly_contribution_krw`)을 Track A와 Track B에 얼마씩 배분할지 구체적 원화/달러 금액으로 제안하십시오.\n\
             - 목표 비중 대비 괴리율(`drift_pct`)이 큰 자산군(국내주 vs 국내상장 해외ETF vs 미국주 vs 미국ETF)의 리밸런싱 우선순위를 정리하십시오.\n\
             - 국내상장 해외ETF(UH/H)와 미국 직접 ETF 간 중복 노출 및 환율 효율성을 점검하십시오."
        }
        StrategyHorizon::Quarterly => {
            "- 2-Track 구조(Track A 목표 비중 vs Track B 목표 비중) 및 내부 자산군 목표 비중의 적정성을 거시/포트폴리오 관점에서 재평가하십시오.\n\
             - 핵심 투자 논리(Thesis), 단일 종목 한도(`max_single_holding_pct`), 현금 하한선(`min_total_cash_pct`) 유지 또는 조정 권고안을 작성하십시오.\n\
             - 향후 1개 분기 동안 하위 월간/주간/일간 전략이 따라야 할 명확한 원칙(Guardrails)을 선언하십시오."
        }
    }
}

#[cfg(test)]
mod tests {
    use chrono::Utc;
    use pbai_core::{
        compute_analytics, AssetClass, CashBalance, Currency, FxExposure, Holding, IpsPolicy,
        PortfolioSnapshot, Track,
    };
    use rust_decimal::dec;
    use uuid::Uuid;

    use super::*;

    #[test]
    fn injects_upper_horizons_and_analytics_into_daily_prompt() {
        let snap = PortfolioSnapshot::new(
            Uuid::new_v4(),
            Utc::now(),
            1,
            "1234***8901".to_string(),
            pbai_core::FxRate::fetched(dec!(1410)),
            vec![Holding {
                symbol: "360750".to_string(),
                name: "TIGER 미국S&P500".to_string(),
                currency: Currency::Krw,
                track: Track::KrwTrack,
                asset_class: AssetClass::KrListedGlobalEtf,
                fx_exposure: FxExposure::KrwUnhedgedGlobal,
                quantity: dec!(100),
                avg_purchase_price: dec!(18000),
                last_price: dec!(20000),
                evaluation_amount: dec!(2000000),
                purchase_amount: dec!(1800000),
                profit_loss: dec!(200000),
                profit_loss_rate: dec!(11.11),
            }],
            vec![
                CashBalance {
                    currency: Currency::Krw,
                    buying_power: dec!(500000),
                },
                CashBalance {
                    currency: Currency::Usd,
                    buying_power: dec!(0),
                },
            ],
        );
        let ips = IpsPolicy::default();
        let analytics = compute_analytics(&snap, &ips, None);
        let quarterly = StrategyReport {
            id: Uuid::new_v4(),
            horizon: StrategyHorizon::Quarterly,
            period_key: "2026-Q4".to_string(),
            created_at: Utc::now(),
            model_used: "claude-opus-4-6".to_string(),
            input_tokens: 100,
            output_tokens: 50,
            summary: "분기 핵심 전략 요약".to_string(),
            integrated_analysis: "통합".to_string(),
            track_a_analysis: "A".to_string(),
            track_b_analysis: "B".to_string(),
            fx_guidance: "고환율시 Track A 우선".to_string(),
            risk_alerts: vec![],
            actions: vec![],
            raw_markdown: String::new(),
        };

        let ctx = AnalysisContext {
            horizon: StrategyHorizon::Daily,
            analytics,
            ips,
            upper_reports: vec![quarterly],
            latest_same_horizon_report: None,
            quant_report: None,
            rebalance_plan: None,
            subagent_brief: Some("Track B 달러 집중 주의".to_string()),
            user_note: Some("장전 브리핑 요청".to_string()),
        };

        let prompt = build_user_prompt(&ctx);
        assert!(prompt.contains("2026-Q4"));
        assert!(prompt.contains("분기 핵심 전략 요약"));
        assert!(prompt.contains("TIGER 미국S&P500"));
        assert!(prompt.contains("Track B 달러 집중 주의"));
        assert!(prompt.contains("장전 브리핑 요청"));
    }

    #[test]
    fn injects_quant_and_rebalance_into_prompts() {
        let snap = PortfolioSnapshot::new(
            Uuid::new_v4(),
            Utc::now(),
            1,
            "1234***8901".to_string(),
            pbai_core::FxRate::fetched(dec!(1400)),
            vec![Holding {
                symbol: "360750".to_string(),
                name: "TIGER 미국S&P500".to_string(),
                currency: Currency::Krw,
                track: Track::KrwTrack,
                asset_class: AssetClass::KrListedGlobalEtf,
                fx_exposure: FxExposure::KrwUnhedgedGlobal,
                quantity: dec!(100),
                avg_purchase_price: dec!(18000),
                last_price: dec!(20000),
                evaluation_amount: dec!(2000000),
                purchase_amount: dec!(1800000),
                profit_loss: dec!(200000),
                profit_loss_rate: dec!(11.11),
            }],
            vec![
                CashBalance {
                    currency: Currency::Krw,
                    buying_power: dec!(500000),
                },
                CashBalance {
                    currency: Currency::Usd,
                    buying_power: dec!(0),
                },
            ],
        );
        let ips = IpsPolicy::default();
        let analytics = compute_analytics(&snap, &ips, None);
        let quant = pbai_core::compute_portfolio_quant(
            &analytics,
            &std::collections::BTreeMap::new(),
            dec!(3.5),
        );
        let rebalance = pbai_core::simulate_rebalance(
            &analytics,
            &ips,
            &pbai_core::RebalanceRequest {
                new_cash_krw: dec!(1_000_000),
                ..Default::default()
            },
        )
        .expect("complete snapshot yields a plan");

        let ctx = AnalysisContext {
            horizon: StrategyHorizon::Monthly,
            analytics: analytics.clone(),
            ips: ips.clone(),
            upper_reports: Vec::new(),
            latest_same_horizon_report: None,
            quant_report: Some(quant.clone()),
            rebalance_plan: Some(rebalance.clone()),
            subagent_brief: None,
            user_note: None,
        };

        let user_prompt = build_user_prompt(&ctx);
        assert!(user_prompt.contains("Rust Quant Engine"));
        assert!(user_prompt.contains("Rust Rebalance Engine"));
        assert!(user_prompt.contains("Sharpe"));

        let advisor_prompt = build_advisor_system_prompt(
            Some(&analytics),
            &ips,
            Some(&quant),
            Some(&rebalance),
            &[],
            None,
        );
        assert!(advisor_prompt.contains("Rust Quant Engine"));
        assert!(advisor_prompt.contains("Rust Rebalance Engine"));
    }

    #[test]
    fn missing_cash_reaches_every_prompt_as_null_with_the_same_notice() {
        let snap = PortfolioSnapshot::new(
            Uuid::new_v4(),
            Utc::now(),
            1,
            "1234***8901".to_string(),
            pbai_core::FxRate::fetched(dec!(1400)),
            Vec::new(),
            vec![CashBalance {
                currency: Currency::Krw,
                buying_power: dec!(500000),
            }],
        );
        let ips = IpsPolicy::default();
        let analytics = compute_analytics(&snap, &ips, None);

        let json = serde_json::to_value(&analytics).unwrap();
        assert!(json["total_cash_krw"].is_null());
        assert!(json["track_b"]["cash_krw"].is_null());
        assert_eq!(json["data_quality"]["totals_complete"], false);

        let notice = "USD 매수 가능 금액 조회 실패: 빠짐";
        let ctx = AnalysisContext {
            horizon: StrategyHorizon::Daily,
            analytics: analytics.clone(),
            ips: ips.clone(),
            upper_reports: Vec::new(),
            latest_same_horizon_report: None,
            quant_report: None,
            rebalance_plan: None,
            subagent_brief: None,
            user_note: None,
        };
        assert!(build_user_prompt(&ctx).contains(notice));
        let advisor = build_advisor_system_prompt(Some(&analytics), &ips, None, None, &[], None);
        assert!(advisor.contains(notice));
        assert!(advisor.contains("0으로 보거나 추정하지 마십시오"));
        let (_, sub_user) =
            crate::build_preanalysis_prompts(&analytics, &ips, StrategyHorizon::Daily, None, None);
        assert!(sub_user.contains(notice));
    }

    #[test]
    fn fallback_fx_reaches_the_prompts_and_fetched_fx_adds_nothing() {
        let ips = IpsPolicy::default();
        let mut snap = PortfolioSnapshot::new(
            Uuid::new_v4(),
            Utc::now(),
            1,
            "1234***8901".to_string(),
            pbai_core::FxRate::fetched(dec!(1400)),
            Vec::new(),
            vec![
                CashBalance {
                    currency: Currency::Krw,
                    buying_power: dec!(1),
                },
                CashBalance {
                    currency: Currency::Usd,
                    buying_power: dec!(1),
                },
            ],
        );
        let fetched = compute_analytics(&snap, &ips, None);
        assert!(data_quality_section(&fetched.data_quality).is_none());

        snap.fx_source = pbai_core::FxSource::ConfigFallback;
        let estimated = compute_analytics(&snap, &ips, None);
        let advisor = build_advisor_system_prompt(Some(&estimated), &ips, None, None, &[], None);
        assert!(advisor.contains("USD/KRW 환율이 대체값"));
        assert!(advisor.contains("fx_estimated가 true"));
        let json = serde_json::to_value(&estimated).unwrap();
        assert_eq!(json["data_quality"]["fx_source"], "config_fallback");
        assert_eq!(json["data_quality"]["fx_estimated"], true);
    }
}
