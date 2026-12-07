use std::time::Duration;

use pbai_core::{
    is_allowed_subagent_model, AgentProfile, ClaudeModelInfo, ConfigError, IpsPolicy,
    OpenAiConfig, PortfolioAnalytics, StrategyHorizon,
};
use reqwest::{Client, StatusCode};
use secrecy::ExposeSecret;
use serde::{Deserialize, Serialize};
use thiserror::Error;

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

/// Non-Claude, non-Gemini OpenAI GPT client dedicated to subagent pre-analysis,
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

    /// Runs a concise GPT pre-analysis brief over the Rust-computed 2-Track analytics
    /// before the main Claude strategist produces the full strategy report.
    pub async fn run_preanalysis_brief(
        &self,
        profile: &AgentProfile,
        analytics: &PortfolioAnalytics,
        ips: &IpsPolicy,
        horizon: StrategyHorizon,
    ) -> Result<(String, u64, u64), SubagentError> {
        is_allowed_subagent_model(&profile.model_id).map_err(SubagentError::DisallowedModel)?;
        let api_key = self.config.require_api_key()?;
        let url = format!(
            "{}/chat/completions",
            self.config.base_url.trim_end_matches('/')
        );

        let analytics_json = serde_json::to_string_pretty(analytics).unwrap_or_default();
        let ips_json = serde_json::to_string_pretty(ips).unwrap_or_default();

        let system = "당신은 메인 전략가(Claude)를 보좌하는 OpenAI GPT 정량 리스크 서브에이전트입니다.\n\
                      반드시 제공된 JSON 수치만 사용해 간결하고 구조화된 사전 점검 브리프(한국어 10~15줄 이내)를 작성하십시오.\n\
                      포함 항목:\n\
                      1) Track A vs Track B 비중 괴리 및 핵심 집중 리스크 Top 3\n\
                      2) 국내상장 해외ETF(UH/H)와 미국직접 ETF 간 실질 중복·환노출 체크포인트\n\
                      3) 메인 전략가가 이번 주기 판단 시 반드시 짚어야 할 핵심 질문 3가지";

        let user = format!(
            "대상 전략 주기: {} ({})\n\n[IPS]\n{}\n\n[정량 스냅샷]\n{}",
            horizon.label_ko(),
            horizon.as_str(),
            ips_json,
            analytics_json
        );

        let payload = ChatCompletionRequest {
            model: &profile.model_id,
            messages: vec![
                ChatMessage {
                    role: "system",
                    content: system.to_string(),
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
    async fn subagent_rejects_claude_and_gemini_at_runtime() {
        let client = OpenAiSubagentClient::new(OpenAiConfig {
            api_key: Some(secrecy::SecretString::from("sk-test-dummy".to_string())),
            base_url: "https://api.openai.com/v1".to_string(),
            subagent_model: "gpt-6.1-terra".to_string(),
        })
        .unwrap();

        let bad_profile = AgentProfile {
            role: AgentRole::ClassifierSummarizer,
            provider: LlmProvider::OpenAiGpt,
            model_id: "gemini-2.5-flash".to_string(),
            effort: EffortLevel::Low,
            max_tokens: 1024,
            custom_instruction: None,
        };

        let dummy_ips = IpsPolicy::default();
        let snap = pbai_core::PortfolioSnapshot {
            id: uuid::Uuid::new_v4(),
            captured_at: chrono::Utc::now(),
            account_seq: 1,
            account_no_masked: "1234***5678".to_string(),
            fx_usd_krw: rust_decimal::dec!(1400),
            holdings: vec![],
            cash: vec![],
        };
        let analytics = pbai_core::compute_analytics(&snap, &dummy_ips, None);

        let err = client
            .run_preanalysis_brief(&bad_profile, &analytics, &dummy_ips, StrategyHorizon::Daily)
            .await
            .expect_err("gemini should be rejected");
        assert!(matches!(err, SubagentError::DisallowedModel(_)));
    }
}
