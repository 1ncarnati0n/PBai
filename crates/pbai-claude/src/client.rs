use std::time::Duration;

use chrono::Utc;
use futures_util::StreamExt;
use pbai_core::{
    infer_provider_for_model, is_allowed_subagent_model, AgentProfile, ClaudeConfig,
    ClaudeModelInfo, ConfigError, EffortLevel, IpsPolicy, LlmProvider, PortfolioAnalytics,
    PortfolioQuantReport, RebalancePlan, StrategyHorizon, StrategyReport,
};
use reqwest::{Client, StatusCode};
use secrecy::ExposeSecret;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use thiserror::Error;
use tracing::warn;

use crate::parser::parse_strategy_response;
use crate::prompt::{build_system_prompt, build_user_prompt, AnalysisContext};

const ANTHROPIC_VERSION: &str = "2023-06-01";

#[derive(Debug, Error)]
pub enum ClaudeError {
    #[error("설정 오류: {0}")]
    Config(#[from] ConfigError),
    #[error("허용되지 않은 Claude 모델: {0}")]
    DisallowedModel(String),
    #[error("HTTP 오류: {0}")]
    Http(#[from] reqwest::Error),
    #[error("Claude API 호출 실패 (status={status}): {body}")]
    Api { status: u16, body: String },
    #[error("SSE 스트림 파싱 오류: {0}")]
    Stream(String),
    #[error("모델 목록 JSON 파싱 오류: {0}")]
    Parse(String),
}

/// Extracted event delta from a single Anthropic SSE `data:` JSON payload.
#[derive(Debug, PartialEq, Eq)]
pub(crate) enum SseEventDelta {
    Text(String),
    InputTokens(u64),
    OutputTokens(u64),
    Ignore,
}

/// Asynchronous streaming client for the Anthropic Messages & Models APIs.
pub struct ClaudeClient {
    config: ClaudeConfig,
    http: Client,
}

#[derive(Serialize)]
struct MessagesRequest<'a> {
    model: &'a str,
    max_tokens: u32,
    stream: bool,
    system: String,
    messages: Vec<MessageParam>,
    #[serde(skip_serializing_if = "Option::is_none")]
    output_config: Option<OutputConfig<'a>>,
}

#[derive(Clone, Copy, Serialize)]
struct OutputConfig<'a> {
    effort: &'a str,
}

#[derive(Clone, Serialize)]
struct MessageParam {
    role: &'static str,
    content: String,
}

#[derive(Deserialize)]
struct ModelsListResponse {
    data: Vec<ClaudeModelInfo>,
}

impl ClaudeClient {
    pub fn new(config: ClaudeConfig) -> Result<Self, ClaudeError> {
        config.require_api_key()?;
        let http = Client::builder()
            .timeout(Duration::from_secs(180))
            .build()?;
        Ok(Self { config, http })
    }

    /// Queries `GET /v1/models` to discover the live list of Claude models available for the active API key.
    pub async fn list_models(&self) -> Result<Vec<ClaudeModelInfo>, ClaudeError> {
        let api_key = self.config.require_api_key()?;
        let url = format!("{}/v1/models", self.config.base_url.trim_end_matches('/'));

        let resp = self
            .http
            .get(&url)
            .header("x-api-key", api_key.expose_secret())
            .header("anthropic-version", ANTHROPIC_VERSION)
            .send()
            .await?;

        let status = resp.status();
        let body = resp.text().await?;
        if status != StatusCode::OK {
            return Err(ClaudeError::Api {
                status: status.as_u16(),
                body,
            });
        }

        parse_models_response(&body)
    }

    /// Streams strategy analysis from Claude using the given `AgentProfile`.
    pub async fn analyze_streaming<F>(
        &self,
        ctx: &AnalysisContext,
        profile: &AgentProfile,
        on_chunk: F,
    ) -> Result<StrategyReport, ClaudeError>
    where
        F: FnMut(&str),
    {
        let mut system = build_system_prompt();
        if let Some(extra) = profile
            .custom_instruction
            .as_deref()
            .filter(|s| !s.trim().is_empty())
        {
            system.push_str("\n\n## 역할별 추가 지침\n");
            system.push_str(extra.trim());
        }

        let messages = vec![MessageParam {
            role: "user",
            content: build_user_prompt(ctx),
        }];

        let (full_text, input_tokens, output_tokens) = self
            .stream_messages(profile, system, messages, on_chunk)
            .await?;

        Ok(parse_strategy_response(
            ctx.horizon,
            Utc::now(),
            profile.model_id.clone(),
            input_tokens,
            output_tokens,
            &full_text,
        ))
    }

    /// Streams a multi-turn advisory chat response from Claude using the given `AgentProfile`.
    /// Returns `(full_reply, input_tokens, output_tokens)`.
    pub async fn chat_streaming<F>(
        &self,
        profile: &AgentProfile,
        system: &str,
        history: &[(String, String)],
        on_chunk: F,
    ) -> Result<(String, u64, u64), ClaudeError>
    where
        F: FnMut(&str),
    {
        let mut system_full = system.to_string();
        if let Some(extra) = profile
            .custom_instruction
            .as_deref()
            .filter(|s| !s.trim().is_empty())
        {
            system_full.push_str("\n\n## 역할별 추가 지침\n");
            system_full.push_str(extra.trim());
        }

        let messages = history
            .iter()
            .map(|(role, content)| MessageParam {
                role: if role == "assistant" {
                    "assistant"
                } else {
                    "user"
                },
                content: content.clone(),
            })
            .collect();

        self.stream_messages(profile, system_full, messages, on_chunk)
            .await
    }

    /// Runs a concise Claude pre-analysis brief over 2-Track analytics, Quant Risk metrics,
    /// and Cash-First Rebalance simulation before the main strategist produces the report.
    pub async fn run_preanalysis_brief(
        &self,
        profile: &AgentProfile,
        analytics: &PortfolioAnalytics,
        ips: &IpsPolicy,
        horizon: StrategyHorizon,
        quant: Option<&PortfolioQuantReport>,
        rebalance: Option<&RebalancePlan>,
    ) -> Result<(String, u64, u64), ClaudeError> {
        is_allowed_subagent_model(&profile.model_id).map_err(ClaudeError::DisallowedModel)?;
        if infer_provider_for_model(&profile.model_id) != LlmProvider::AnthropicClaude {
            return Err(ClaudeError::DisallowedModel(format!(
                "ClaudeClient 는 Anthropic Claude 모델만 실행할 수 있습니다 (입력됨: '{}')",
                profile.model_id
            )));
        }

        let (mut system, user) =
            crate::subagent::build_preanalysis_prompts(analytics, ips, horizon, quant, rebalance);
        if let Some(extra) = profile
            .custom_instruction
            .as_deref()
            .filter(|s| !s.trim().is_empty())
        {
            system.push_str("\n\n## 역할별 추가 지침\n");
            system.push_str(extra.trim());
        }

        let messages = vec![MessageParam {
            role: "user",
            content: user,
        }];
        let (text, in_t, out_t) = self
            .stream_messages(profile, system, messages, |_| {})
            .await?;
        Ok((text.trim().to_string(), in_t, out_t))
    }

    async fn stream_messages<F>(
        &self,
        profile: &AgentProfile,
        system: String,
        messages: Vec<MessageParam>,
        mut on_chunk: F,
    ) -> Result<(String, u64, u64), ClaudeError>
    where
        F: FnMut(&str),
    {
        let api_key = self.config.require_api_key()?;
        let url = format!(
            "{}/v1/messages",
            self.config.base_url.trim_end_matches('/')
        );

        let initial_effort = if profile.effort == EffortLevel::Medium {
            None
        } else {
            Some(OutputConfig {
                effort: profile.effort.as_str(),
            })
        };

        let mut resp = self
            .send_messages_request(&url, api_key.expose_secret(), profile, &system, &messages, initial_effort)
            .await?;

        if resp.status() == StatusCode::BAD_REQUEST && initial_effort.is_some() {
            let body = resp.text().await.unwrap_or_default();
            if body.contains("output_config") || body.contains("effort") {
                warn!(
                    "모델 '{}' 이(가) output_config.effort 를 지원하지 않아 기본값으로 재시도합니다.",
                    profile.model_id
                );
                resp = self
                    .send_messages_request(&url, api_key.expose_secret(), profile, &system, &messages, None)
                    .await?;
            } else {
                return Err(ClaudeError::Api { status: 400, body });
            }
        }

        let status = resp.status();
        if status != StatusCode::OK {
            let body = resp.text().await.unwrap_or_default();
            return Err(ClaudeError::Api {
                status: status.as_u16(),
                body,
            });
        }

        let mut stream = resp.bytes_stream();
        let mut buffer = String::new();
        let mut full_text = String::new();
        let mut input_tokens = 0_u64;
        let mut output_tokens = 0_u64;

        while let Some(chunk_res) = stream.next().await {
            let bytes = chunk_res?;
            buffer.push_str(&String::from_utf8_lossy(&bytes));

            while let Some(pos) = buffer.find('\n') {
                let line = buffer[..pos].trim_end_matches('\r').to_string();
                buffer.drain(..=pos);

                if let Some(data) = line.strip_prefix("data: ") {
                    match parse_sse_data(data) {
                        SseEventDelta::Text(txt) => {
                            on_chunk(&txt);
                            full_text.push_str(&txt);
                        }
                        SseEventDelta::InputTokens(n) => input_tokens = n,
                        SseEventDelta::OutputTokens(n) => output_tokens = n,
                        SseEventDelta::Ignore => {}
                    }
                }
            }
        }

        if let Some(data) = buffer.trim().strip_prefix("data: ") {
            match parse_sse_data(data) {
                SseEventDelta::Text(txt) => {
                    on_chunk(&txt);
                    full_text.push_str(&txt);
                }
                SseEventDelta::InputTokens(n) => input_tokens = n,
                SseEventDelta::OutputTokens(n) => output_tokens = n,
                SseEventDelta::Ignore => {}
            }
        }

        Ok((full_text, input_tokens, output_tokens))
    }

    async fn send_messages_request(
        &self,
        url: &str,
        api_key: &str,
        profile: &AgentProfile,
        system: &str,
        messages: &[MessageParam],
        output_config: Option<OutputConfig<'_>>,
    ) -> Result<reqwest::Response, ClaudeError> {
        let payload = MessagesRequest {
            model: &profile.model_id,
            max_tokens: profile.max_tokens,
            stream: true,
            system: system.to_string(),
            messages: messages.to_vec(),
            output_config,
        };

        Ok(self
            .http
            .post(url)
            .header("x-api-key", api_key)
            .header("anthropic-version", ANTHROPIC_VERSION)
            .header("content-type", "application/json")
            .json(&payload)
            .send()
            .await?)
    }
}

pub(crate) fn parse_models_response(body: &str) -> Result<Vec<ClaudeModelInfo>, ClaudeError> {
    let parsed: ModelsListResponse =
        serde_json::from_str(body).map_err(|e| ClaudeError::Parse(format!("{e} | {body}")))?;
    Ok(parsed.data)
}

pub(crate) fn parse_sse_data(data: &str) -> SseEventDelta {
    let trimmed = data.trim();
    if trimmed.is_empty() || trimmed == "[DONE]" {
        return SseEventDelta::Ignore;
    }

    let Ok(val) = serde_json::from_str::<Value>(trimmed) else {
        return SseEventDelta::Ignore;
    };

    match val.get("type").and_then(|v| v.as_str()) {
        Some("content_block_delta") => {
            if let Some(txt) = val
                .get("delta")
                .and_then(|d| d.get("text"))
                .and_then(|t| t.as_str())
            {
                return SseEventDelta::Text(txt.to_string());
            }
            SseEventDelta::Ignore
        }
        Some("message_start") => {
            if let Some(n) = val
                .get("message")
                .and_then(|m| m.get("usage"))
                .and_then(|u| u.get("input_tokens"))
                .and_then(|t| t.as_u64())
            {
                return SseEventDelta::InputTokens(n);
            }
            SseEventDelta::Ignore
        }
        Some("message_delta") => {
            if let Some(n) = val
                .get("usage")
                .and_then(|u| u.get("output_tokens"))
                .and_then(|t| t.as_u64())
            {
                return SseEventDelta::OutputTokens(n);
            }
            SseEventDelta::Ignore
        }
        _ => SseEventDelta::Ignore,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_anthropic_sse_deltas_and_usage() {
        let start = r#"{"type":"message_start","message":{"usage":{"input_tokens":321}}}"#;
        assert_eq!(parse_sse_data(start), SseEventDelta::InputTokens(321));

        let text =
            r#"{"type":"content_block_delta","index":0,"delta":{"type":"text_delta","text":"안녕"}}"#;
        assert_eq!(parse_sse_data(text), SseEventDelta::Text("안녕".to_string()));

        let end = r#"{"type":"message_delta","usage":{"output_tokens":99}}"#;
        assert_eq!(parse_sse_data(end), SseEventDelta::OutputTokens(99));
    }

    #[test]
    fn parses_v1_models_response_json() {
        let json = r#"{
            "data": [
                {
                    "id": "claude-opus-5-5",
                    "display_name": "Claude Opus 5.5",
                    "created_at": "2026-11-01T00:00:00Z",
                    "type": "model"
                },
                {
                    "id": "claude-sonnet-5-5",
                    "display_name": "Claude Sonnet 5.5",
                    "created_at": "2026-10-15T00:00:00Z",
                    "type": "model"
                }
            ],
            "has_more": false
        }"#;

        let models = parse_models_response(json).expect("parse models");
        assert_eq!(models.len(), 2);
        assert_eq!(models[0].id, "claude-opus-5-5");
        assert_eq!(models[1].display_name, "Claude Sonnet 5.5");
    }
}
