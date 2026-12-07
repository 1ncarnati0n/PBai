use std::time::Duration;

use chrono::Utc;
use futures_util::StreamExt;
use pbai_core::{ClaudeConfig, ConfigError, StrategyHorizon, StrategyReport};
use reqwest::{Client, StatusCode};
use secrecy::ExposeSecret;
use serde::Serialize;
use serde_json::Value;
use thiserror::Error;

use crate::parser::parse_strategy_response;
use crate::prompt::{build_system_prompt, build_user_prompt, AnalysisContext};

#[derive(Debug, Error)]
pub enum ClaudeError {
    #[error("설정 오류: {0}")]
    Config(#[from] ConfigError),
    #[error("HTTP 오류: {0}")]
    Http(#[from] reqwest::Error),
    #[error("Claude API 호출 실패 (status={status}): {body}")]
    Api { status: u16, body: String },
    #[error("SSE 스트림 파싱 오류: {0}")]
    Stream(String),
}

/// Extracted event delta from a single Anthropic SSE `data:` JSON payload.
#[derive(Debug, PartialEq, Eq)]
pub(crate) enum SseEventDelta {
    Text(String),
    InputTokens(u64),
    OutputTokens(u64),
    Ignore,
}

/// Asynchronous streaming client for the Anthropic Messages API.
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
}

#[derive(Serialize)]
struct MessageParam {
    role: &'static str,
    content: String,
}

impl ClaudeClient {
    pub fn new(config: ClaudeConfig) -> Result<Self, ClaudeError> {
        config.require_api_key()?;
        let http = Client::builder()
            .timeout(Duration::from_secs(180))
            .build()?;
        Ok(Self { config, http })
    }

    pub fn model_for(&self, horizon: StrategyHorizon) -> &str {
        match horizon {
            StrategyHorizon::Daily => &self.config.model_daily,
            StrategyHorizon::Weekly | StrategyHorizon::Monthly | StrategyHorizon::Quarterly => {
                &self.config.model_strategic
            }
        }
    }

    /// Streams strategy analysis from Claude, invoking `on_chunk` for each live text delta.
    pub async fn analyze_streaming<F>(
        &self,
        ctx: &AnalysisContext,
        mut on_chunk: F,
    ) -> Result<StrategyReport, ClaudeError>
    where
        F: FnMut(&str),
    {
        let api_key = self.config.require_api_key()?;
        let model = self.model_for(ctx.horizon).to_string();
        let url = format!(
            "{}/v1/messages",
            self.config.base_url.trim_end_matches('/')
        );

        let payload = MessagesRequest {
            model: &model,
            max_tokens: 4096,
            stream: true,
            system: build_system_prompt(),
            messages: vec![MessageParam {
                role: "user",
                content: build_user_prompt(ctx),
            }],
        };

        let resp = self
            .http
            .post(&url)
            .header("x-api-key", api_key.expose_secret())
            .header("anthropic-version", "2023-06-01")
            .header("content-type", "application/json")
            .json(&payload)
            .send()
            .await?;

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

        Ok(parse_strategy_response(
            ctx.horizon,
            Utc::now(),
            model,
            input_tokens,
            output_tokens,
            &full_text,
        ))
    }

    /// Streams a multi-turn advisory chat response from Claude using `model_daily`.
    /// Returns `(full_reply, input_tokens, output_tokens)`.
    pub async fn chat_streaming<F>(
        &self,
        system: &str,
        history: &[(String, String)],
        mut on_chunk: F,
    ) -> Result<(String, u64, u64), ClaudeError>
    where
        F: FnMut(&str),
    {
        let api_key = self.config.require_api_key()?;
        let model = self.config.model_daily.clone();
        let url = format!(
            "{}/v1/messages",
            self.config.base_url.trim_end_matches('/')
        );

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

        let payload = MessagesRequest {
            model: &model,
            max_tokens: 2048,
            stream: true,
            system: system.to_string(),
            messages,
        };

        let resp = self
            .http
            .post(&url)
            .header("x-api-key", api_key.expose_secret())
            .header("anthropic-version", "2023-06-01")
            .header("content-type", "application/json")
            .json(&payload)
            .send()
            .await?;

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
}
