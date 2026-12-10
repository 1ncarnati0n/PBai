use std::collections::HashSet;

use pbai_core::{
    ActionKind, ActionPriority, ActionStatus, StrategyAction, StrategyHorizon, Track,
};
use rust_decimal::Decimal;
use uuid::Uuid;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum SidePanelMode {
    #[default]
    Chat,
    Task,
}

impl SidePanelMode {
    pub fn as_str(&self) -> &'static str {
        match self {
            SidePanelMode::Chat => "chat",
            SidePanelMode::Task => "task",
        }
    }

    pub fn from_str_lossy(raw: &str) -> Self {
        match raw.trim().to_ascii_lowercase().as_str() {
            "task" => SidePanelMode::Task,
            _ => SidePanelMode::Chat,
        }
    }

    pub fn label_ko(&self) -> &'static str {
        match self {
            SidePanelMode::Chat => "Chat",
            SidePanelMode::Task => "Task",
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub enum ContextChip {
    Symbol(String),
    IpsPolicy,
    RebalancePlan,
    QuantRisk,
    StrategyHorizon(StrategyHorizon),
}

impl ContextChip {
    pub fn label(&self) -> String {
        match self {
            ContextChip::Symbol(sym) => format!("종목: {sym}"),
            ContextChip::IpsPolicy => "IPS 정책".to_string(),
            ContextChip::RebalancePlan => "리밸런싱".to_string(),
            ContextChip::QuantRisk => "퀀트 리스크".to_string(),
            ContextChip::StrategyHorizon(h) => format!("{} 전략", h.label_ko()),
        }
    }

    pub fn chip_id(&self) -> String {
        match self {
            ContextChip::Symbol(sym) => format!("sym:{sym}"),
            ContextChip::IpsPolicy => "ips".to_string(),
            ContextChip::RebalancePlan => "rebalance".to_string(),
            ContextChip::QuantRisk => "quant".to_string(),
            ContextChip::StrategyHorizon(h) => format!("strategy:{}", h.as_str()),
        }
    }
}

#[derive(Clone, Debug)]
pub struct InlineActionProposal {
    pub id: Uuid,
    pub track: Option<Track>,
    pub symbol: Option<String>,
    pub action_kind: ActionKind,
    pub suggested_amount_krw: Option<Decimal>,
    pub suggested_amount_usd: Option<Decimal>,
    pub rationale: String,
    pub priority: ActionPriority,
    pub status: ActionStatus,
    pub saved_to_checklist: bool,
}

impl InlineActionProposal {
    pub fn to_strategy_action(&self, horizon: StrategyHorizon) -> StrategyAction {
        StrategyAction {
            id: self.id,
            horizon,
            track: self.track,
            symbol: self.symbol.clone(),
            action_kind: self.action_kind,
            suggested_amount_krw: self.suggested_amount_krw,
            suggested_amount_usd: self.suggested_amount_usd,
            rationale: self.rationale.clone(),
            priority: self.priority,
            status: self.status,
            user_note: Some("AI Side Panel Task 제안".to_string()),
        }
    }
}

#[derive(Clone, Debug)]
pub struct ChatMessage {
    pub role: String,
    pub content: String,
    pub mode: SidePanelMode,
    pub context_labels: Vec<String>,
    pub proposals: Vec<InlineActionProposal>,
}

#[derive(Clone, Copy, Debug)]
pub struct SlashCommandSpec {
    pub command: &'static str,
    pub title: &'static str,
    pub description: &'static str,
}

pub const SLASH_COMMANDS: &[SlashCommandSpec] = &[
    SlashCommandSpec {
        command: "/daily",
        title: "일간 전략 파이프라인",
        description: "상위 전략·IPS 기반 오늘의 브리핑 및 매매 체크리스트 생성",
    },
    SlashCommandSpec {
        command: "/weekly",
        title: "주간 리스크 점검",
        description: "주간 성과·환율 기여도·편중 리스크 분석 실행",
    },
    SlashCommandSpec {
        command: "/monthly",
        title: "월간 자산배분 실행",
        description: "월 신규 적립금 Track A/B 배분·리밸런싱 전략 수립",
    },
    SlashCommandSpec {
        command: "/quarterly",
        title: "분기 CIO 리뷰",
        description: "IPS 목표비중·투자논리·현금 한도 분기 점검 실행",
    },
    SlashCommandSpec {
        command: "/rebalance",
        title: "Cash-First 리밸런싱 분석",
        description: "현재 적립금/괴리율 기반 실행안과 체크리스트 카드 생성",
    },
    SlashCommandSpec {
        command: "/check-fx",
        title: "실질 환노출(UH/H) 점검",
        description: "원화/헤지 vs 달러 실질 노출 및 환율 기준선 진단",
    },
    SlashCommandSpec {
        command: "/compare",
        title: "종목 비교 분석",
        description: "고정된 종목 또는 지정 티커 간 성과·리스크·중복 비교",
    },
    SlashCommandSpec {
        command: "/clear",
        title: "현재 대화 비우기",
        description: "현재 화면/공유 스레드 내역을 초기화합니다",
    },
];

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ParsedSlashCommand {
    RunStrategy(StrategyHorizon),
    RebalanceTask(String),
    CheckFxTask,
    CompareTask(Vec<String>),
    ClearThread,
}

pub fn parse_slash_command(raw: &str) -> Option<ParsedSlashCommand> {
    let trimmed = raw.trim();
    if !trimmed.starts_with('/') {
        return None;
    }
    let mut parts = trimmed.split_whitespace();
    let cmd = parts.next()?.to_ascii_lowercase();
    let rest: Vec<String> = parts.map(|s| s.trim().to_string()).filter(|s| !s.is_empty()).collect();

    match cmd.as_str() {
        "/daily" => Some(ParsedSlashCommand::RunStrategy(StrategyHorizon::Daily)),
        "/weekly" => Some(ParsedSlashCommand::RunStrategy(StrategyHorizon::Weekly)),
        "/monthly" => Some(ParsedSlashCommand::RunStrategy(StrategyHorizon::Monthly)),
        "/quarterly" => Some(ParsedSlashCommand::RunStrategy(StrategyHorizon::Quarterly)),
        "/rebalance" => Some(ParsedSlashCommand::RebalanceTask(rest.join(" "))),
        "/check-fx" => Some(ParsedSlashCommand::CheckFxTask),
        "/compare" => {
            let syms = rest
                .into_iter()
                .map(|s| s.trim_start_matches('@').to_ascii_uppercase())
                .filter(|s| !s.is_empty())
                .collect();
            Some(ParsedSlashCommand::CompareTask(syms))
        }
        "/clear" => Some(ParsedSlashCommand::ClearThread),
        _ => None,
    }
}

pub fn matching_slash_commands(input: &str) -> Vec<&'static SlashCommandSpec> {
    let trimmed = input.trim_start();
    if !trimmed.starts_with('/') {
        return Vec::new();
    }
    let token = trimmed
        .split_whitespace()
        .next()
        .unwrap_or("/")
        .to_ascii_lowercase();
    SLASH_COMMANDS
        .iter()
        .filter(|spec| spec.command.starts_with(&token))
        .collect()
}

pub fn extract_trailing_mention_query(input: &str) -> Option<&str> {
    if input.ends_with(char::is_whitespace) {
        return None;
    }
    let token = input.rsplit(char::is_whitespace).next()?;
    token.strip_prefix('@')
}

pub fn strip_trailing_mention_token(input: &str) -> String {
    if input.ends_with(char::is_whitespace) {
        return input.to_string();
    }
    match input.rfind(char::is_whitespace) {
        Some(idx) => {
            let tail = &input[idx + 1..];
            if tail.starts_with('@') {
                input[..=idx].to_string()
            } else {
                input.to_string()
            }
        }
        None => {
            if input.starts_with('@') {
                String::new()
            } else {
                input.to_string()
            }
        }
    }
}

pub fn extract_inline_mentions(input: &str, known_symbols: &[String]) -> Vec<ContextChip> {
    let mut out = Vec::new();
    let mut seen = HashSet::new();

    for raw_tok in input.split_whitespace() {
        let Some(after_at) = raw_tok.strip_prefix('@') else {
            continue;
        };
        let clean = after_at
            .trim_end_matches(|c: char| matches!(c, ',' | '.' | ':' | ';' | '!' | '?' | ')' | ']'))
            .trim();
        if clean.is_empty() {
            continue;
        }
        let lower = clean.to_ascii_lowercase();
        let chip = match lower.as_str() {
            "ips" => Some(ContextChip::IpsPolicy),
            "rebalance" | "리밸런싱" => Some(ContextChip::RebalancePlan),
            "quant" | "퀀트" | "리스크" => Some(ContextChip::QuantRisk),
            "daily" | "일간" | "일간전략" => Some(ContextChip::StrategyHorizon(StrategyHorizon::Daily)),
            "weekly" | "주간" | "주간전략" => Some(ContextChip::StrategyHorizon(StrategyHorizon::Weekly)),
            "monthly" | "월간" | "월간전략" => Some(ContextChip::StrategyHorizon(StrategyHorizon::Monthly)),
            "quarterly" | "분기" | "분기전략" => Some(ContextChip::StrategyHorizon(StrategyHorizon::Quarterly)),
            _ => known_symbols
                .iter()
                .find(|s| s.eq_ignore_ascii_case(clean))
                .map(|s| ContextChip::Symbol(s.clone())),
        };
        if let Some(c) = chip {
            if seen.insert(c.clone()) {
                out.push(c);
            }
        }
    }

    out
}

struct RawActionItem {
    track: Option<String>,
    symbol: Option<String>,
    action_kind: String,
    suggested_amount_krw: Option<Decimal>,
    suggested_amount_usd: Option<Decimal>,
    rationale: String,
    priority: String,
}

fn parse_decimal_value(v: &serde_json::Value) -> Option<Decimal> {
    if let Some(s) = v.as_str() {
        s.trim().parse::<Decimal>().ok()
    } else if let Some(n) = v.as_i64() {
        Some(Decimal::from(n))
    } else if let Some(n) = v.as_u64() {
        Some(Decimal::from(n))
    } else {
        v.as_f64().and_then(Decimal::from_f64_retain)
    }
}

fn parse_raw_action_value(v: &serde_json::Value) -> Option<RawActionItem> {
    let obj = v.as_object()?;
    let rationale = obj
        .get("rationale")
        .and_then(|x| x.as_str())
        .unwrap_or_default()
        .to_string();
    let action_kind = obj
        .get("action_kind")
        .and_then(|x| x.as_str())
        .unwrap_or_default()
        .to_string();
    let priority = obj
        .get("priority")
        .and_then(|x| x.as_str())
        .unwrap_or_default()
        .to_string();
    let track = obj
        .get("track")
        .and_then(|x| x.as_str())
        .map(str::to_string);
    let symbol = obj
        .get("symbol")
        .and_then(|x| x.as_str())
        .map(str::to_string);
    let suggested_amount_krw = obj.get("suggested_amount_krw").and_then(parse_decimal_value);
    let suggested_amount_usd = obj.get("suggested_amount_usd").and_then(parse_decimal_value);
    if rationale.trim().is_empty() && symbol.is_none() && action_kind.trim().is_empty() {
        return None;
    }
    Some(RawActionItem {
        track,
        symbol,
        action_kind,
        suggested_amount_krw,
        suggested_amount_usd,
        rationale,
        priority,
    })
}

pub fn parse_inline_action_proposals(raw: &str) -> (String, Vec<InlineActionProposal>) {
    for tag in ["```pbai-actions", "```json"] {
        let mut search_from = 0usize;
        while let Some(rel_start) = raw[search_from..].find(tag) {
            let block_start = search_from + rel_start;
            let after_tag = block_start + tag.len();
            let Some(rel_end) = raw[after_tag..].find("```") else {
                break;
            };
            let block_end = after_tag + rel_end + 3;
            let body = raw[after_tag..after_tag + rel_end].trim();

            if let Ok(val) = serde_json::from_str::<serde_json::Value>(body) {
                let arr_opt = val
                    .as_array()
                    .or_else(|| val.get("actions").and_then(|a| a.as_array()));
                if let Some(arr) = arr_opt {
                    let items: Vec<RawActionItem> =
                        arr.iter().filter_map(parse_raw_action_value).collect();
                    if !items.is_empty() {
                        let proposals = items.into_iter().map(convert_raw_action).collect();
                        let cleaned = format!(
                            "{}{}",
                            raw[..block_start].trim_end(),
                            raw[block_end..].trim_start()
                        )
                        .trim()
                        .to_string();
                        return (cleaned, proposals);
                    }
                }
            }
            search_from = block_end;
        }
    }

    (raw.to_string(), Vec::new())
}

fn convert_raw_action(a: RawActionItem) -> InlineActionProposal {
    InlineActionProposal {
        id: Uuid::new_v4(),
        track: a.track.as_deref().and_then(parse_track),
        symbol: a.symbol.filter(|s| !s.trim().is_empty()),
        action_kind: parse_action_kind(&a.action_kind),
        suggested_amount_krw: a.suggested_amount_krw,
        suggested_amount_usd: a.suggested_amount_usd,
        rationale: a.rationale,
        priority: parse_priority(&a.priority),
        status: ActionStatus::Pending,
        saved_to_checklist: false,
    }
}

fn parse_track(s: &str) -> Option<Track> {
    match s.trim().to_ascii_lowercase().as_str() {
        "krw_track" | "track_a" | "a" => Some(Track::KrwTrack),
        "usd_direct_track" | "track_b" | "b" => Some(Track::UsdDirectTrack),
        _ => None,
    }
}

fn parse_action_kind(s: &str) -> ActionKind {
    match s.trim().to_ascii_lowercase().as_str() {
        "buy" => ActionKind::Buy,
        "sell" => ActionKind::Sell,
        "rebalance" => ActionKind::Rebalance,
        "hold" => ActionKind::Hold,
        "fx_convert" => ActionKind::FxConvert,
        _ => ActionKind::Watch,
    }
}

fn parse_priority(s: &str) -> ActionPriority {
    match s.trim().to_ascii_lowercase().as_str() {
        "high" => ActionPriority::High,
        "low" => ActionPriority::Low,
        _ => ActionPriority::Medium,
    }
}

#[cfg(test)]
mod tests {
    use rust_decimal::dec;

    use super::*;

    #[test]
    fn parses_slash_commands_and_matching() {
        assert_eq!(
            parse_slash_command("/daily"),
            Some(ParsedSlashCommand::RunStrategy(StrategyHorizon::Daily))
        );
        assert_eq!(
            parse_slash_command("/compare @nvda 360750"),
            Some(ParsedSlashCommand::CompareTask(vec![
                "NVDA".to_string(),
                "360750".to_string()
            ]))
        );
        assert_eq!(
            parse_slash_command("/check-fx"),
            Some(ParsedSlashCommand::CheckFxTask)
        );
        assert_eq!(parse_slash_command("/clear"), Some(ParsedSlashCommand::ClearThread));
        assert_eq!(parse_slash_command("hello"), None);

        let matches = matching_slash_commands("/re");
        assert_eq!(matches.len(), 1);
        assert_eq!(matches[0].command, "/rebalance");
    }

    #[test]
    fn extracts_mentions_and_strips_trailing_token() {
        assert_eq!(extract_trailing_mention_query("비중 점검 @nv"), Some("nv"));
        assert_eq!(extract_trailing_mention_query("비중 점검 @nv "), None);
        assert_eq!(strip_trailing_mention_token("비중 점검 @nv"), "비중 점검 ");
        assert_eq!(strip_trailing_mention_token("@nv"), "");

        let known = vec!["NVDA".to_string(), "360750".to_string()];
        let chips = extract_inline_mentions(
            "@nvda @IPS @리밸런싱 @월간전략 중복 확인해줘",
            &known,
        );
        assert_eq!(
            chips,
            vec![
                ContextChip::Symbol("NVDA".to_string()),
                ContextChip::IpsPolicy,
                ContextChip::RebalancePlan,
                ContextChip::StrategyHorizon(StrategyHorizon::Monthly),
            ]
        );
    }

    #[test]
    fn parses_pbai_actions_block_and_falls_back_gracefully() {
        let raw = r#"현재 환율 기준 Track A 우선 적립을 권장합니다.

```pbai-actions
[
  {
    "track": "krw_track",
    "symbol": "360750",
    "action_kind": "buy",
    "suggested_amount_krw": 700000,
    "suggested_amount_usd": null,
    "rationale": "목표 비중 괴리 보정",
    "priority": "high"
  }
]
```"#;

        let (cleaned, proposals) = parse_inline_action_proposals(raw);
        assert_eq!(cleaned, "현재 환율 기준 Track A 우선 적립을 권장합니다.");
        assert_eq!(proposals.len(), 1);
        assert_eq!(proposals[0].symbol.as_deref(), Some("360750"));
        assert_eq!(proposals[0].action_kind, ActionKind::Buy);
        assert_eq!(proposals[0].suggested_amount_krw, Some(dec!(700000)));
        assert_eq!(proposals[0].priority, ActionPriority::High);

        let plain = "일반 마크다운 답변입니다.";
        let (fallback_text, fallback_items) = parse_inline_action_proposals(plain);
        assert_eq!(fallback_text, plain);
        assert!(fallback_items.is_empty());
    }
}
