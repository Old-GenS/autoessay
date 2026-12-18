//! autoessay-pipeline — the engine behind the autoessay CLI and desktop app.
//!
//! It holds the five pipeline phases (research, outline, drafting, evaluation,
//! revision), the orchestrator that runs them end to end, typed progress
//! events with cancellation ([`events`]), the pre-run check ([`preflight`])
//! and the project-folder reader and editor ([`project`]).
//!
//! Everything is designed for offline testability: every phase function takes
//! "&impl LlmClient", so a test hands it a MockLlm with canned responses and no
//! HTTP is ever touched. See llm.rs for the seam and tests/ for the coverage.

pub mod demo;
pub mod docs;
pub mod domains;
pub mod error;
pub mod events;
pub mod export;
pub mod llm;
pub mod orchestrator;
pub mod phases;
pub mod preflight;
pub mod project;
pub mod sources;
pub mod styles;
pub mod verify;

pub use error::{CliError, CliResult, PipelineError, PipelineResult};
pub use events::{
    EventSink, FnSink, NullSink, ObservedLlm, PipelineEvent, RunContext, RunSummary, Stage,
    StdoutSink, VecSink,
};
pub use llm::{
    ChatMessage, ChatRequest, LlmClient, LlmResponse, MockLlm, ProviderLlm, Route, UsageTotals,
};
pub use tokio_util::sync::CancellationToken;
