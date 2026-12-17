//! Progress events and the run context (event sink + cancellation).
//!
//! The pipeline never prints. It reports what it is doing as typed
//! [`PipelineEvent`]s through an [`EventSink`]: the CLI's sink prints the same
//! `[autoessay] ...` lines it always has, and the desktop app's sink forwards
//! each event to its window. A [`RunContext`] carries the sink together with a
//! cancellation token, so a run can be stopped between stages, between
//! sections and in the middle of a model call.

use std::sync::{Arc, Mutex};

use autoessay_core::Scores;
use serde::{Deserialize, Serialize};
use tokio_util::sync::CancellationToken;

use crate::error::{PipelineError, PipelineResult};
use crate::llm::{ChatRequest, LlmClient, LlmResponse, Route, UsageTotals};

/// The stages a run goes through, in order.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Stage {
    /// Writing seed.md.
    Seed,
    /// One research call; writes research.md and sources.json.
    Research,
    /// Crossref lookups for the extracted sources.
    VerifySources,
    /// Writing outline.md.
    Outline,
    /// Scoring the outline and regenerating it once when weak.
    OutlineReview,
    /// Draft, evaluate and revise every section.
    Sections,
    /// Joining the sections into essay.md.
    Assemble,
}

impl Stage {
    /// The progress line the CLI has always printed when this stage starts,
    /// or `None` for stages it never announced.
    pub fn cli_line(self) -> Option<&'static str> {
        match self {
            Stage::Research => Some("Phase 1: Research"),
            Stage::VerifySources => Some("Phase 1a: Verifying sources (Crossref)"),
            Stage::Outline => Some("Phase 1b: Outline"),
            Stage::OutlineReview => Some("Phase 1c: Outline review"),
            Stage::Seed | Stage::Sections | Stage::Assemble => None,
        }
    }
}

/// End-of-run figures, sent with [`PipelineEvent::Finished`].
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct RunSummary {
    /// Where the project was written.
    pub project_dir: String,
    /// Words in essay.md.
    pub word_count: u32,
    /// The requested length.
    pub target_words: u32,
    /// Mean of every section's final scores.
    pub overall_score: Option<f64>,
    /// Number of sections.
    pub sections: u32,
    /// Sections whose final version passed evaluation.
    pub sections_passed: u32,
    /// True when at least one section stopped on a score plateau.
    pub plateau_detected: bool,
    /// One-line style metrics summary for the whole essay.
    pub style_summary: String,
    /// Token usage for the whole run.
    pub prompt_tokens: u64,
    /// Completion tokens for the whole run.
    pub completion_tokens: u64,
    /// Model calls made.
    pub calls: u64,
}

/// Everything a run reports while it works.
///
/// Serialized with a `type` tag (`{"type": "section_started", ...}`) so the
/// desktop window can switch on it.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum PipelineEvent {
    /// The run passed its checks and created its project folder.
    RunStarted {
        project_dir: String,
        profile: String,
        target_words: u32,
    },
    /// A stage began.
    StageStarted { stage: Stage },
    /// A stage ended.
    StageFinished { stage: Stage },
    /// Crossref verification finished.
    SourcesVerified {
        total: u32,
        verified: u32,
        summary: String,
    },
    /// The outline is final (after review and any regeneration).
    OutlineReady {
        sections: Vec<String>,
        review_passed: Option<bool>,
    },
    /// A section began drafting.
    SectionStarted {
        id: String,
        title: String,
        index: u32,
        total: u32,
    },
    /// A section's first draft is on disk.
    Drafted { id: String },
    /// A version of a section was scored. `cycle` counts from 1.
    Evaluated {
        id: String,
        cycle: u32,
        scores: Scores,
        passed: bool,
        flags: u32,
    },
    /// A revision was written. `cycle` counts from 1.
    Revised { id: String, cycle: u32 },
    /// A section is final.
    SectionDone {
        id: String,
        passed: bool,
        plateau: bool,
        cycles: u32,
        scores: Scores,
    },
    /// Running token totals, sent after every model call.
    Usage {
        prompt_tokens: u64,
        completion_tokens: u64,
        calls: u64,
    },
    /// A progress note worth showing (e.g. "Outline passed review").
    Info { message: String },
    /// Something went wrong but the run carries on.
    Warning { message: String },
    /// The run completed.
    Finished { summary: RunSummary },
    /// The run stopped with an error. Files written so far are kept.
    Failed {
        stage: Option<Stage>,
        message: String,
    },
    /// The run was cancelled. Files written so far are kept.
    Cancelled { stage: Option<Stage> },
}

/// Where a run's events go.
pub trait EventSink: Send + Sync {
    /// Receive one event. Must not block for long: it runs on the pipeline's
    /// task.
    fn emit(&self, event: PipelineEvent);
}

/// Drops every event.
#[derive(Debug, Default, Clone, Copy)]
pub struct NullSink;

impl EventSink for NullSink {
    fn emit(&self, _event: PipelineEvent) {}
}

/// Prints the progress lines the CLI has always printed (`[autoessay] ...`).
///
/// Events that had no line before (scores, usage, revisions) stay silent, so
/// CLI output is unchanged.
#[derive(Debug, Default, Clone, Copy)]
pub struct StdoutSink;

impl StdoutSink {
    /// The text this sink prints for an event, without the `[autoessay] `
    /// prefix, or `None` when it prints nothing.
    pub fn line_for(event: &PipelineEvent) -> Option<String> {
        match event {
            PipelineEvent::StageStarted { stage } => stage.cli_line().map(str::to_string),
            PipelineEvent::SourcesVerified { summary, .. } => Some(summary.clone()),
            PipelineEvent::SectionStarted { id, title, .. } => {
                Some(format!("Phase 2-4: Section {id} — {title}"))
            }
            PipelineEvent::Info { message } | PipelineEvent::Warning { message } => {
                Some(message.clone())
            }
            PipelineEvent::Finished { summary } => Some(format!(
                "Pipeline complete: {} words (target {}), {}",
                summary.word_count, summary.target_words, summary.style_summary
            )),
            _ => None,
        }
    }
}

impl EventSink for StdoutSink {
    fn emit(&self, event: PipelineEvent) {
        if let Some(line) = Self::line_for(&event) {
            println!("[autoessay] {line}");
        }
    }
}

/// Collects every event in memory. For tests and for replaying a run.
#[derive(Debug, Default)]
pub struct VecSink {
    events: Mutex<Vec<PipelineEvent>>,
}

impl VecSink {
    /// An empty collector.
    pub fn new() -> Self {
        Self::default()
    }

    /// Every event received so far, in order.
    pub fn events(&self) -> Vec<PipelineEvent> {
        match self.events.lock() {
            Ok(guard) => guard.clone(),
            Err(poisoned) => poisoned.into_inner().clone(),
        }
    }
}

impl EventSink for VecSink {
    fn emit(&self, event: PipelineEvent) {
        match self.events.lock() {
            Ok(mut guard) => guard.push(event),
            Err(poisoned) => poisoned.into_inner().push(event),
        }
    }
}

/// Forwards every event to a closure.
pub struct FnSink<F>(pub F);

impl<F> EventSink for FnSink<F>
where
    F: Fn(PipelineEvent) + Send + Sync,
{
    fn emit(&self, event: PipelineEvent) {
        (self.0)(event);
    }
}

/// What a run needs besides its configuration: where events go and how to
/// stop it.
#[derive(Clone)]
pub struct RunContext {
    /// Receives every progress event.
    pub sink: Arc<dyn EventSink>,
    /// Cancel this to stop the run at the next check or model call.
    pub cancel: CancellationToken,
}

impl std::fmt::Debug for RunContext {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("RunContext")
            .field("cancelled", &self.cancel.is_cancelled())
            .finish()
    }
}

impl Default for RunContext {
    fn default() -> Self {
        Self::silent()
    }
}

impl RunContext {
    /// A context that drops events and is never cancelled.
    pub fn silent() -> Self {
        RunContext {
            sink: Arc::new(NullSink),
            cancel: CancellationToken::new(),
        }
    }

    /// A context that prints the CLI's progress lines.
    pub fn stdout() -> Self {
        RunContext {
            sink: Arc::new(StdoutSink),
            cancel: CancellationToken::new(),
        }
    }

    /// A context with the given sink and a fresh token.
    pub fn with_sink(sink: Arc<dyn EventSink>) -> Self {
        RunContext {
            sink,
            cancel: CancellationToken::new(),
        }
    }

    /// Send one event.
    pub fn emit(&self, event: PipelineEvent) {
        self.sink.emit(event);
    }

    /// Send an [`PipelineEvent::Info`].
    pub fn info(&self, message: impl Into<String>) {
        self.emit(PipelineEvent::Info {
            message: message.into(),
        });
    }

    /// Send a [`PipelineEvent::Warning`].
    pub fn warn(&self, message: impl Into<String>) {
        self.emit(PipelineEvent::Warning {
            message: message.into(),
        });
    }

    /// Return `Err(Cancelled)` when the run has been cancelled.
    pub fn check(&self) -> PipelineResult<()> {
        if self.cancel.is_cancelled() {
            Err(PipelineError::Cancelled)
        } else {
            Ok(())
        }
    }

    /// Run a future, returning `Err(Cancelled)` as soon as the run is
    /// cancelled instead of waiting for it.
    pub async fn race<T, F>(&self, future: F) -> PipelineResult<T>
    where
        F: std::future::Future<Output = PipelineResult<T>>,
    {
        tokio::select! {
            biased;
            () = self.cancel.cancelled() => Err(PipelineError::Cancelled),
            result = future => result,
        }
    }
}

/// An [`LlmClient`] wrapper that races every call against the run's
/// cancellation token and reports running usage after each call.
pub struct ObservedLlm<'a, C> {
    inner: &'a C,
    ctx: &'a RunContext,
}

impl<'a, C: LlmClient> ObservedLlm<'a, C> {
    /// Wrap a client for one run.
    pub fn new(inner: &'a C, ctx: &'a RunContext) -> Self {
        ObservedLlm { inner, ctx }
    }
}

impl<C: LlmClient + Sync> LlmClient for ObservedLlm<'_, C> {
    async fn chat(&self, request: ChatRequest) -> PipelineResult<LlmResponse> {
        self.ctx.check()?;
        let response = self.ctx.race(self.inner.chat(request)).await?;
        let totals = self.inner.usage_totals();
        self.ctx.emit(PipelineEvent::Usage {
            prompt_tokens: totals.prompt_tokens,
            completion_tokens: totals.completion_tokens,
            calls: totals.calls,
        });
        Ok(response)
    }

    fn route_for_role(&self, role: &str) -> Option<Route> {
        self.inner.route_for_role(role)
    }

    fn usage_totals(&self) -> UsageTotals {
        self.inner.usage_totals()
    }

    fn reset_usage(&self) {
        self.inner.reset_usage();
    }

    fn missing_credentials(&self) -> Option<String> {
        self.inner.missing_credentials()
    }
}
