//! Hierarchical Daily/Weekly/Monthly/Quarterly strategy agent powered by Anthropic Claude,
//! paired with a dual-provider (Anthropic Claude or OpenAI GPT) subagent for pre-analysis.

pub mod client;
pub mod parser;
pub mod prompt;
pub mod subagent;

pub use client::{ClaudeClient, ClaudeError};
pub use parser::parse_strategy_response;
pub use prompt::{
    build_advisor_system_prompt, build_system_prompt, build_user_prompt, data_quality_section,
    AnalysisContext,
};
pub use subagent::{
    build_preanalysis_prompts, run_subagent_preanalysis, OpenAiSubagentClient, SubagentError,
    SubagentRunResult,
};
