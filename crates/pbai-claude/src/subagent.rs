use std::time::Duration;

use pbai_core::{
    infer_provider_for_model, is_allowed_subagent_model, AgentProfile, ClaudeConfig,
    ClaudeModelInfo, ConfigError, IpsPolicy, LlmProvider, OpenAiConfig, PortfolioAnalytics,
    PortfolioQuantReport, RebalancePlan, StrategyHorizon,
};
use reqwest::{Client, StatusCode};
use secrecy::ExposeSecret;
use serde::{Deserialize, Serialize};
use thiserror::Error;

use crate::ClaudeClient;

#[derive(Debug, Error)]
pub enum SubagentError {
    #[error("설정 오류: {0}")]
    Config(#[from] ConfigError),
    #[error("허용되지 않은 서브에이전트 모델: {0}")]
    DisallowedModel(String),
    #[error("HTTP 오류: {0}")]
    Http(#[from] reqwest::Error),
    #[error("OpenAI GPT API 호출 실패 (status={status}): {body}")]
    Api { status: u16, body: String },
    #[error("응답 파싱 오류: {0}")]
    Parse(String),
}

/// Builds the shared system + user prompt pair used by both Claude and OpenAI GPT
/// subagents for pre-analysis brief generation.
pub fn build_preanalysis_prompts(
    analytics: &PortfolioAnalytics,
    ips: &IpsPolicy,
    horizon: StrategyHorizon,
    quant: Option<&PortfolioQuantReport>,
    rebalance: Option<&RebalancePlan>,
) -> (String, String) {
    let analytics_json = serde_json::to_string_pretty(analytics).unwrap_or_default();
    let ips_json = serde_json::to_string_pretty(ips).unwrap_or_default();

    let system = "당신은 메인 전략가(Claude)를 보좌하는 정량 리스크 사전분석 서브에이전트입니다.\n\
                  반드시 제공된 JSON 수치만 사용해 간결하고 구조화된 사전 점검 브리프(한국어 10~15줄 이내)를 작성하십시오.\n\
                  포함 항목:\n\
                  1) Track A vs Track B 비중 괴리, 고상관 종목 쌍(≥0.85), 1일 95% VaR 리스크 Top 3\n\
                  2) 국내상장 해외ETF(UH/H)와 미국직접 ETF 간 실질 중복·환노출 체크포인트\n\
                  3) Cash-First 리밸런싱 우선순위 및 메인 전략가가 짚어야 할 핵심 질문 3가지"
        .to_string();

    let mut user = String::new();
    if let Some(dq) = crate::prompt::data_quality_section(&analytics.data_quality) {
        user.push_str(&dq);
        user.push('\n');
    }
    user.push_str(&format!(
        "대상 전략 주기: {} ({})\n\n[IPS]\n{}\n\n[정량 스냅샷]\n{}",
        horizon.label_ko(),
        horizon.as_str(),
        ips_json,
        analytics_json
    ));
    if let Some(q) = quant {
        let q_json = serde_json::to_string_pretty(q).unwrap_or_default();
        user.push_str(&format!("\n\n[정량 리스크·상관계수]\n{q_json}"));
    }
    if let Some(plan) = rebalance {
        let p_json = serde_json::to_string_pretty(plan).unwrap_or_default();
        user.push_str(&format!("\n\n[Cash-First 리밸런싱]\n{p_json}"));
    }

    (system, user)
}

/// Output metadata returned from unified dual-provider subagent execution.
#[derive(Debug, Clone)]
pub struct SubagentRunResult {
    pub brief: String,
    pub provider: LlmProvider,
    pub model_id: String,
    pub input_tokens: u64,
    pub output_tokens: u64,
    pub used_fallback: bool,
}

/// Executes the pre-analysis subagent on the configured provider (Anthropic Claude or
/// OpenAI GPT), automatically falling back to the other configured provider if the
/// selected provider's API key is missing.
#[allow(clippy::too_many_arguments)]
pub async fn run_subagent_preanalysis(
    claude_cfg: &ClaudeConfig,
    openai_cfg: &OpenAiConfig,
    profile: &AgentProfile,
    analytics: &PortfolioAnalytics,
    ips: &IpsPolicy,
    horizon: StrategyHorizon,
    quant: Option<&PortfolioQuantReport>,
    rebalance: Option<&RebalancePlan>,
) -> Result<SubagentRunResult, String> {
    is_allowed_subagent_model(&profile.model_id)?;
    let target_provider = infer_provider_for_model(&profile.model_id);

    match target_provider {
        LlmProvider::AnthropicClaude => {
            if claude_cfg.is_configured() {
                let client =
                    ClaudeClient::new(claude_cfg.clone()).map_err(|e| e.to_string())?;
                let (brief, input_tokens, output_tokens) = client
                    .run_preanalysis_brief(profile, analytics, ips, horizon, quant, rebalance)
                    .await
                    .map_err(|e| e.to_string())?;
                Ok(SubagentRunResult {
                    brief,
                    provider: LlmProvider::AnthropicClaude,
                    model_id: profile.model_id.clone(),
                    input_tokens,
                    output_tokens,
                    used_fallback: false,
                })
            } else if openai_cfg.is_configured() {
                let mut fb_profile = profile.clone();
                fb_profile.provider = LlmProvider::OpenAiGpt;
                fb_profile.model_id = openai_cfg.subagent_model.clone();
                let client =
                    OpenAiSubagentClient::new(openai_cfg.clone()).map_err(|e| e.to_string())?;
                let (brief, input_tokens, output_tokens) = client
                    .run_preanalysis_brief(&fb_profile, analytics, ips, horizon, quant, rebalance)
                    .await
                    .map_err(|e| e.to_string())?;
                Ok(SubagentRunResult {
                    brief,
                    provider: LlmProvider::OpenAiGpt,
                    model_id: fb_profile.model_id,
                    input_tokens,
                    output_tokens,
                    used_fallback: true,
                })
            } else {
                Err("ANTHROPIC_API_KEY / OPENAI_API_KEY 모두 미설정".to_string())
            }
        }
        LlmProvider::OpenAiGpt => {
            if openai_cfg.is_configured() {
                let client =
                    OpenAiSubagentClient::new(openai_cfg.clone()).map_err(|e| e.to_string())?;
                let (brief, input_tokens, output_tokens) = client
                    .run_preanalysis_brief(profile, analytics, ips, horizon, quant, rebalance)
                    .await
                    .map_err(|e| e.to_string())?;
                Ok(SubagentRunResult {
                    brief,
                    provider: LlmProvider::OpenAiGpt,
                    model_id: profile.model_id.clone(),
                    input_tokens,
                    output_tokens,
                    used_fallback: false,
                })
            } else if claude_cfg.is_configured() {
                let mut fb_profile = profile.clone();
                fb_profile.provider = LlmProvider::AnthropicClaude;
                let candidate = claude_cfg
                    .model_classifier
                    .as_deref()
                    .filter(|m| {
                        is_allowed_subagent_model(m).is_ok()
                            && infer_provider_for_model(m) == LlmProvider::AnthropicClaude
                    })
                    .unwrap_or("claude-haiku-5-5");
                fb_profile.model_id = candidate.to_string();
                let client =
                    ClaudeClient::new(claude_cfg.clone()).map_err(|e| e.to_string())?;
                let (brief, input_tokens, output_tokens) = client
                    .run_preanalysis_brief(&fb_profile, analytics, ips, horizon, quant, rebalance)
                    .await
                    .map_err(|e| e.to_string())?;
                Ok(SubagentRunResult {
                    brief,
                    provider: LlmProvider::AnthropicClaude,
                    model_id: fb_profile.model_id,
                    input_tokens,
                    output_tokens,
                    used_fallback: true,
                })
            } else {
                Err("OPENAI_API_KEY / ANTHROPIC_API_KEY 모두 미설정".to_string())
            }
        }
    }
}

/// OpenAI GPT client dedicated to OpenAI-backed subagent pre-analysis,
/// classification, and portfolio brief generation.
pub struct OpenAiSubagentClient {
    config: OpenAiConfig,
    http: Client,
}

#[derive(Serialize)]
struct ChatCompletionRequest<'a> {
    model: &'a str,
    messages: Vec<ChatMessage>,
    max_completion_tokens: u32,
}

#[derive(Serialize)]
struct ChatMessage {
    role: &'static str,
    content: String,
}

#[derive(Deserialize)]
struct ChatCompletionResponse {
    choices: Vec<ChatChoice>,
    #[serde(default)]
    usage: Option<ChatUsage>,
}

#[derive(Deserialize)]
struct ChatChoice {
    message: ChatChoiceMessage,
}

#[derive(Deserialize)]
struct ChatChoiceMessage {
    #[serde(default)]
    content: Option<String>,
}

#[derive(Deserialize)]
struct ChatUsage {
    #[serde(default)]
    prompt_tokens: u64,
    #[serde(default)]
    completion_tokens: u64,
}

#[derive(Deserialize)]
struct OpenAiModelsList {
    data: Vec<OpenAiModelEntry>,
}

#[derive(Deserialize)]
struct OpenAiModelEntry {
    id: String,
    #[serde(default)]
    created: Option<i64>,
}

impl OpenAiSubagentClient {
    pub fn new(config: OpenAiConfig) -> Result<Self, SubagentError> {
        config.require_api_key()?;
        let http = Client::builder()
            .timeout(Duration::from_secs(90))
            .build()?;
        Ok(Self { config, http })
    }

    /// Fetches `/models` from OpenAI and filters strictly to GPT/reasoning chat models
    /// (never Claude or Gemini, and excluding audio/embedding/image models).
    pub async fn list_gpt_models(&self) -> Result<Vec<ClaudeModelInfo>, SubagentError> {
        let api_key = self.config.require_api_key()?;
        let url = format!("{}/models", self.config.base_url.trim_end_matches('/'));

        let resp = self
            .http
            .get(&url)
            .bearer_auth(api_key.expose_secret())
            .send()
            .await?;

        let status = resp.status();
        let body = resp.text().await?;
        if status != StatusCode::OK {
            return Err(SubagentError::Api {
                status: status.as_u16(),
                body,
            });
        }

        filter_gpt_models_response(&body)
    }

    /// Runs a concise GPT pre-analysis brief over the Rust-computed 2-Track analytics,
    /// Quant Risk metrics, and Cash-First Rebalance simulation before Claude produces the strategy report.
    pub async fn run_preanalysis_brief(
        &self,
        profile: &AgentProfile,
        analytics: &PortfolioAnalytics,
        ips: &IpsPolicy,
        horizon: StrategyHorizon,
        quant: Option<&PortfolioQuantReport>,
        rebalance: Option<&RebalancePlan>,
    ) -> Result<(String, u64, u64), SubagentError> {
        is_allowed_subagent_model(&profile.model_id).map_err(SubagentError::DisallowedModel)?;
        if infer_provider_for_model(&profile.model_id) != LlmProvider::OpenAiGpt {
            return Err(SubagentError::DisallowedModel(format!(
                "OpenAiSubagentClient 는 OpenAI 모델만 실행할 수 있습니다 (입력됨: '{}')",
                profile.model_id
            )));
        }
        let api_key = self.config.require_api_key()?;
        let url = format!(
            "{}/chat/completions",
            self.config.base_url.trim_end_matches('/')
        );

        let (mut system, user) =
            build_preanalysis_prompts(analytics, ips, horizon, quant, rebalance);
        if let Some(extra) = profile
            .custom_instruction
            .as_deref()
            .filter(|s| !s.trim().is_empty())
        {
            system.push_str("\n\n## 역할별 추가 지침\n");
            system.push_str(extra.trim());
        }

        let payload = ChatCompletionRequest {
            model: &profile.model_id,
            messages: vec![
                ChatMessage {
                    role: "system",
                    content: system,
                },
                ChatMessage {
                    role: "user",
                    content: user,
                },
            ],
            max_completion_tokens: profile.max_tokens.max(512),
        };

        let resp = self
            .http
            .post(&url)
            .bearer_auth(api_key.expose_secret())
            .json(&payload)
            .send()
            .await?;

        let status = resp.status();
        let body = resp.text().await?;
        if status != StatusCode::OK {
            return Err(SubagentError::Api {
                status: status.as_u16(),
                body,
            });
        }

        let parsed: ChatCompletionResponse = serde_json::from_str(&body)
            .map_err(|e| SubagentError::Parse(format!("{e} | {body}")))?;

        let text = parsed
            .choices
            .into_iter()
            .filter_map(|c| c.message.content)
            .collect::<Vec<_>>()
            .join("\n")
            .trim()
            .to_string();

        let (prompt_tokens, completion_tokens) = parsed
            .usage
            .map(|u| (u.prompt_tokens, u.completion_tokens))
            .unwrap_or((0, 0));

        Ok((text, prompt_tokens, completion_tokens))
    }
}

pub(crate) fn filter_gpt_models_response(
    body: &str,
) -> Result<Vec<ClaudeModelInfo>, SubagentError> {
    let parsed: OpenAiModelsList =
        serde_json::from_str(body).map_err(|e| SubagentError::Parse(format!("{e} | {body}")))?;

    let mut entries: Vec<OpenAiModelEntry> = parsed
        .data
        .into_iter()
        .filter(|m| is_gpt_chat_model_id(&m.id))
        .collect();

    entries.sort_by(|a, b| b.created.unwrap_or(0).cmp(&a.created.unwrap_or(0)));

    Ok(entries
        .into_iter()
        .map(|m| ClaudeModelInfo {
            display_name: m.id.clone(),
            id: m.id,
            created_at: m.created.map(|ts| ts.to_string()),
        })
        .collect())
}

fn is_gpt_chat_model_id(id: &str) -> bool {
    if is_allowed_subagent_model(id).is_err() {
        return false;
    }
    let lower = id.to_lowercase();
    if lower.contains("claude") {
        return false;
    }
    let is_chat_family = lower.starts_with("gpt-")
        || lower.starts_with("o1")
        || lower.starts_with("o3")
        || lower.starts_with("o4");
    if !is_chat_family {
        return false;
    }
    const EXCLUDE: &[&str] = &[
        "embedding",
        "whisper",
        "tts",
        "dall-e",
        "moderation",
        "audio",
        "realtime",
        "transcribe",
        "image",
        "search",
    ];
    !EXCLUDE.iter().any(|kw| lower.contains(kw))
}

#[cfg(test)]
mod tests {
    use pbai_core::{AgentRole, EffortLevel, LlmProvider};

    use super::*;

    #[test]
    fn filters_openai_models_to_gpt_chat_and_excludes_claude_gemini() {
        let json = r#"{
            "data": [
                {"id": "gpt-6.1-terra", "created": 1790000200},
                {"id": "gpt-6-luna", "created": 1790000100},
                {"id": "gpt-4o-realtime-preview", "created": 1790000050},
                {"id": "text-embedding-3-large", "created": 1790000010},
                {"id": "claude-sonnet-5-5", "created": 1790000300},
                {"id": "gemini-2.5-pro", "created": 1790000400}
            ]
        }"#;

        let models = filter_gpt_models_response(json).expect("filter gpt models");
        let ids: Vec<&str> = models.iter().map(|m| m.id.as_str()).collect();
        assert_eq!(ids, vec!["gpt-6.1-terra", "gpt-6-luna"]);
    }

    #[tokio::test]
    async fn openai_subagent_rejects_claude_and_gemini_and_claude_subagent_rejects_non_claude() {
        let client = OpenAiSubagentClient::new(OpenAiConfig {
            api_key: Some(secrecy::SecretString::from("sk-test-dummy".to_string())),
            base_url: "https://api.openai.com/v1".to_string(),
            subagent_model: "gpt-6.1-terra".to_string(),
            subagent_model_override: None,
        })
        .unwrap();

        let bad_gemini_profile = AgentProfile {
            role: AgentRole::ClassifierSummarizer,
            provider: LlmProvider::OpenAiGpt,
            model_id: "gemini-2.5-flash".to_string(),
            effort: EffortLevel::Low,
            max_tokens: 1024,
            custom_instruction: None,
        };
        let claude_profile = AgentProfile {
            role: AgentRole::ClassifierSummarizer,
            provider: LlmProvider::AnthropicClaude,
            model_id: "claude-haiku-5-5".to_string(),
            effort: EffortLevel::Low,
            max_tokens: 1024,
            custom_instruction: None,
        };
        let gpt_profile = AgentProfile {
            role: AgentRole::ClassifierSummarizer,
            provider: LlmProvider::OpenAiGpt,
            model_id: "gpt-6.1-terra".to_string(),
            effort: EffortLevel::Low,
            max_tokens: 1024,
            custom_instruction: None,
        };

        let dummy_ips = IpsPolicy::default();
        let snap = pbai_core::PortfolioSnapshot::new(
            uuid::Uuid::new_v4(),
            chrono::Utc::now(),
            1,
            "1234***5678".to_string(),
            pbai_core::FxRate::fetched(rust_decimal::dec!(1400)),
            vec![],
            zero_cash(),
        );
        let analytics = pbai_core::compute_analytics(&snap, &dummy_ips, None);

        let err = client
            .run_preanalysis_brief(
                &bad_gemini_profile,
                &analytics,
                &dummy_ips,
                StrategyHorizon::Daily,
                None,
                None,
            )
            .await
            .expect_err("gemini should be rejected");
        assert!(matches!(err, SubagentError::DisallowedModel(_)));

        let err_claude_on_oai = client
            .run_preanalysis_brief(
                &claude_profile,
                &analytics,
                &dummy_ips,
                StrategyHorizon::Daily,
                None,
                None,
            )
            .await
            .expect_err("claude id should be rejected by OpenAI endpoint");
        assert!(matches!(err_claude_on_oai, SubagentError::DisallowedModel(_)));

        let claude_client = ClaudeClient::new(ClaudeConfig {
            api_key: Some(secrecy::SecretString::from("sk-ant-dummy".to_string())),
            model_daily: "claude-sonnet-5-5".to_string(),
            model_strategic: "claude-opus-5-5".to_string(),
            model_quarterly: None,
            model_monthly: None,
            model_weekly: None,
            model_advisor: None,
            model_classifier: None,
            base_url: "https://api.anthropic.com".to_string(),
        })
        .unwrap();
        let err_gpt_on_claude = claude_client
            .run_preanalysis_brief(
                &gpt_profile,
                &analytics,
                &dummy_ips,
                StrategyHorizon::Daily,
                None,
                None,
            )
            .await
            .expect_err("gpt id should be rejected by Claude endpoint");
        assert!(matches!(
            err_gpt_on_claude,
            crate::ClaudeError::DisallowedModel(_)
        ));
    }

    #[test]
    fn shared_preanalysis_prompts_include_analytics_ips_and_optional_quant_rebalance() {
        let ips = IpsPolicy::default();
        let snap = pbai_core::PortfolioSnapshot::new(
            uuid::Uuid::new_v4(),
            chrono::Utc::now(),
            1,
            "1234***5678".to_string(),
            pbai_core::FxRate::fetched(rust_decimal::dec!(1400)),
            vec![],
            zero_cash(),
        );
        let analytics = pbai_core::compute_analytics(&snap, &ips, None);
        let quant = pbai_core::compute_portfolio_quant(
            &analytics,
            &std::collections::BTreeMap::new(),
            rust_decimal::dec!(3.5),
        );
        let plan = pbai_core::simulate_rebalance(
            &analytics,
            &ips,
            &pbai_core::RebalanceRequest::default(),
        )
        .expect("complete snapshot yields a plan");

        let (sys, usr) = build_preanalysis_prompts(
            &analytics,
            &ips,
            StrategyHorizon::Daily,
            Some(&quant),
            Some(&plan),
        );
        assert!(sys.contains("정량 리스크 사전분석 서브에이전트"));
        assert!(usr.contains("[IPS]"));
        assert!(usr.contains("[정량 스냅샷]"));
        assert!(usr.contains("[정량 리스크·상관계수]"));
        assert!(usr.contains("[Cash-First 리밸런싱]"));
    }

    /// Known zero balances; the fixtures used to pass no entries, which read as 0 before.
    fn zero_cash() -> Vec<pbai_core::CashBalance> {
        [pbai_core::Currency::Krw, pbai_core::Currency::Usd]
            .into_iter()
            .map(|currency| pbai_core::CashBalance {
                currency,
                buying_power: rust_decimal::Decimal::ZERO,
            })
            .collect()
    }
}
