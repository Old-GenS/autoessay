//! autoessay-cli — the command-line front end for the autoessay pipeline.
//!
//! The engine (phases, orchestrator, events, project files) lives in the
//! `autoessay-pipeline` crate, which the desktop app shares. This crate adds
//! the clap command surface in [`cli`] and re-exports the engine modules under
//! their old paths, so `autoessay_cli::orchestrator::run_pipeline` and friends
//! keep working.

pub mod cli;

pub use autoessay_pipeline::{
    demo, docs, domains, error, events, export, llm, orchestrator, phases, preflight, project,
    sources, styles, verify,
};

pub use autoessay_pipeline::error::{CliError, CliResult};
pub use autoessay_pipeline::llm::{
    ChatMessage, ChatRequest, LlmClient, LlmResponse, MockLlm, ProviderLlm, Route, UsageTotals,
};
