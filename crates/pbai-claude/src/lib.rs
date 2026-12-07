//! Hierarchical Daily/Weekly/Monthly/Quarterly strategy agent powered by Anthropic Claude.

pub mod client;
pub mod parser;
pub mod prompt;

pub use client::{ClaudeClient, ClaudeError};
pub use parser::parse_strategy_response;
pub use prompt::{build_system_prompt, build_user_prompt, AnalysisContext};
