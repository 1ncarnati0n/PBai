//! Hierarchical Daily/Weekly/Monthly/Quarterly strategy agent powered by Anthropic Claude,
//! paired with an OpenAI GPT subagent client (never Claude/Gemini) for pre-analysis.

pub mod client;
pub mod parser;
pub mod prompt;
pub mod subagent;

pub use client::{ClaudeClient, ClaudeError};
pub use parser::parse_strategy_response;
pub use prompt::{build_system_prompt, build_user_prompt, AnalysisContext};
pub use subagent::{OpenAiSubagentClient, SubagentError};
