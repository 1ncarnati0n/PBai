use chrono::{DateTime, Utc};
use pbai_core::{
    ActionKind, ActionPriority, ActionStatus, StrategyAction, StrategyHorizon, StrategyReport,
    Track,
};
use rust_decimal::Decimal;
use serde::Deserialize;
use tracing::warn;
use uuid::Uuid;

#[derive(Debug, Deserialize)]
struct ParsedPayload {
    #[serde(default)]
    summary: String,
    #[serde(default)]
    integrated_analysis: String,
    #[serde(default)]
    track_a_analysis: String,
    #[serde(default)]
    track_b_analysis: String,
    #[serde(default)]
    fx_guidance: String,
    #[serde(default)]
    risk_alerts: Vec<String>,
    #[serde(default)]
    actions: Vec<ParsedAction>,
}

#[derive(Debug, Deserialize)]
struct ParsedAction {
    #[serde(default)]
    track: Option<String>,
    #[serde(default)]
    symbol: Option<String>,
    #[serde(default)]
    action_kind: String,
    #[serde(default)]
    suggested_amount_krw: Option<Decimal>,
    #[serde(default)]
    suggested_amount_usd: Option<Decimal>,
    #[serde(default)]
    rationale: String,
    #[serde(default)]
    priority: String,
}

/// Parses Claude's raw response (JSON code block + Markdown narrative) into a `StrategyReport`.
/// Falls back gracefully if structured JSON is missing so API responses are never discarded.
pub fn parse_strategy_response(
    horizon: StrategyHorizon,
    now: DateTime<Utc>,
    model_used: String,
    input_tokens: u64,
    output_tokens: u64,
    raw_text: &str,
) -> StrategyReport {
    let period_key = horizon.period_key(now);

    if let Some(json_str) = extract_json_block(raw_text) {
        match serde_json::from_str::<ParsedPayload>(&json_str) {
            Ok(parsed) => {
                let actions = parsed
                    .actions
                    .into_iter()
                    .map(|a| StrategyAction {
                        id: Uuid::new_v4(),
                        horizon,
                        track: a.track.as_deref().and_then(parse_track),
                        symbol: a.symbol.filter(|s| !s.trim().is_empty()),
                        action_kind: parse_action_kind(&a.action_kind),
                        suggested_amount_krw: a.suggested_amount_krw,
                        suggested_amount_usd: a.suggested_amount_usd,
                        rationale: a.rationale,
                        priority: parse_priority(&a.priority),
                        status: ActionStatus::Pending,
                        user_note: None,
                    })
                    .collect();

                return StrategyReport {
                    id: Uuid::new_v4(),
                    horizon,
                    period_key,
                    created_at: now,
                    model_used,
                    input_tokens,
                    output_tokens,
                    summary: if parsed.summary.trim().is_empty() {
                        first_non_empty_lines(raw_text, 2)
                    } else {
                        parsed.summary
                    },
                    integrated_analysis: parsed.integrated_analysis,
                    track_a_analysis: parsed.track_a_analysis,
                    track_b_analysis: parsed.track_b_analysis,
                    fx_guidance: parsed.fx_guidance,
                    risk_alerts: parsed.risk_alerts,
                    actions,
                    raw_markdown: raw_text.to_string(),
                };
            }
            Err(e) => {
                warn!("Claude JSON 블록 파싱 실패, Markdown 폴백으로 저장합니다: {e}");
            }
        }
    } else {
        warn!("Claude 응답에서 JSON 블록을 찾지 못해 Markdown 폴백으로 저장합니다.");
    }

    StrategyReport {
        id: Uuid::new_v4(),
        horizon,
        period_key,
        created_at: now,
        model_used,
        input_tokens,
        output_tokens,
        summary: first_non_empty_lines(raw_text, 2),
        integrated_analysis: raw_text.to_string(),
        track_a_analysis: String::new(),
        track_b_analysis: String::new(),
        fx_guidance: String::new(),
        risk_alerts: vec!["구조화된 JSON 파싱 폴백: 원문 Markdown을 참조하세요.".to_string()],
        actions: vec![],
        raw_markdown: raw_text.to_string(),
    }
}

fn extract_json_block(text: &str) -> Option<String> {
    if let Some(start) = text.find("```json") {
        let rest = &text[start + "```json".len()..];
        if let Some(end) = rest.find("```") {
            return Some(rest[..end].trim().to_string());
        }
    }
    if let Some(start) = text.find('{') {
        if let Some(end) = text.rfind('}') {
            if end > start {
                return Some(text[start..=end].to_string());
            }
        }
    }
    None
}

fn parse_track(s: &str) -> Option<Track> {
    match s.trim().to_lowercase().as_str() {
        "krw_track" | "track_a" | "a" => Some(Track::KrwTrack),
        "usd_direct_track" | "track_b" | "b" => Some(Track::UsdDirectTrack),
        _ => None,
    }
}

fn parse_action_kind(s: &str) -> ActionKind {
    match s.trim().to_lowercase().as_str() {
        "buy" => ActionKind::Buy,
        "sell" => ActionKind::Sell,
        "rebalance" => ActionKind::Rebalance,
        "hold" => ActionKind::Hold,
        "fx_convert" => ActionKind::FxConvert,
        _ => ActionKind::Watch,
    }
}

fn parse_priority(s: &str) -> ActionPriority {
    match s.trim().to_lowercase().as_str() {
        "high" => ActionPriority::High,
        "low" => ActionPriority::Low,
        _ => ActionPriority::Medium,
    }
}

fn first_non_empty_lines(text: &str, max_lines: usize) -> String {
    text.lines()
        .map(str::trim)
        .filter(|l| !l.is_empty() && !l.starts_with("```"))
        .take(max_lines)
        .collect::<Vec<_>>()
        .join(" ")
}

#[cfg(test)]
mod tests {
    use rust_decimal::dec;

    use super::*;

    #[test]
    fn parses_structured_json_and_markdown_response() {
        let raw = r#"```json
{
  "summary": "Track A 비중이 목표 대비 소폭 낮아 월 적립금을 원화 트랙에 우선 배분합니다.",
  "integrated_analysis": "전체 균형 양호",
  "track_a_analysis": "TIGER 미국S&P500 적립 유지",
  "track_b_analysis": "VOO 보유 지속",
  "fx_guidance": "환율 1415원 중립 구간",
  "risk_alerts": ["단일 종목 비중 점검"],
  "actions": [
    {
      "track": "krw_track",
      "symbol": "360750",
      "action_kind": "buy",
      "suggested_amount_krw": 600000,
      "suggested_amount_usd": null,
      "rationale": "목표 비중 괴리 보정",
      "priority": "high"
    }
  ]
}
```

### 상세 브리핑
- 오늘은 적립식 매수 기준만 확인합니다."#;

        let report = parse_strategy_response(
            StrategyHorizon::Daily,
            Utc::now(),
            "claude-sonnet-4-6".to_string(),
            1200,
            450,
            raw,
        );
        assert_eq!(report.actions.len(), 1);
        assert_eq!(report.actions[0].track, Some(Track::KrwTrack));
        assert_eq!(report.actions[0].suggested_amount_krw, Some(dec!(600000)));
        assert_eq!(report.actions[0].action_kind, ActionKind::Buy);
        assert_eq!(report.actions[0].priority, ActionPriority::High);
    }

    #[test]
    fn falls_back_gracefully_when_json_missing() {
        let raw = "마크다운만 반환된 응답입니다.\n핵심 전략을 유지하세요.";
        let report = parse_strategy_response(
            StrategyHorizon::Weekly,
            Utc::now(),
            "claude-opus-4-6".to_string(),
            100,
            50,
            raw,
        );
        assert!(report.actions.is_empty());
        assert!(report.raw_markdown.contains("핵심 전략을 유지하세요."));
        assert!(!report.risk_alerts.is_empty());
    }
}
