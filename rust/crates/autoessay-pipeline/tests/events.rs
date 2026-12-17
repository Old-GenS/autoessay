// Tests are the one place where unwrap/expect/panic! are allowed.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

//! Progress events, cancellation, the missing-key check and demo mode.

use std::path::PathBuf;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::Arc;
use std::time::Duration;

use autoessay_core::{ProjectState, RunStatus};
use autoessay_pipeline::demo::DemoLlm;
use autoessay_pipeline::events::{FnSink, PipelineEvent, RunContext, Stage, StdoutSink, VecSink};
use autoessay_pipeline::llm::{ChatRequest, LlmClient, LlmResponse, MockLlm};
use autoessay_pipeline::orchestrator::{run_pipeline_with, PipelineConfig};
use autoessay_pipeline::phases::ReviseConfig;
use autoessay_pipeline::styles::load_profile;
use autoessay_pipeline::{PipelineError, PipelineResult};

static COUNTER: AtomicU64 = AtomicU64::new(0);

fn temp_dir() -> PathBuf {
    let n = COUNTER.fetch_add(1, Ordering::SeqCst);
    std::env::temp_dir().join(format!("autoessay-events-test-{}-{n}", std::process::id()))
}

fn config(dir: PathBuf, review_outline: bool) -> PipelineConfig {
    PipelineConfig {
        seed: "Why walking matters".to_string(),
        notes: None,
        profile_name: "magazine".to_string(),
        audience_level: 3,
        target_words: 1200,
        project_dir: dir,
        verbose: false,
        verify_sources: false,
        review_outline,
        double_judge: false,
        crossref_email: None,
        revise: ReviseConfig {
            max_cycles: 3,
            ..ReviseConfig::default()
        },
    }
}

fn read_state(dir: &std::path::Path) -> ProjectState {
    ProjectState::from_json(&std::fs::read_to_string(dir.join("state.json")).unwrap()).unwrap()
}

/// Event names in order, dropping usage ticks (one per model call).
fn names(events: &[PipelineEvent]) -> Vec<String> {
    events
        .iter()
        .filter(|e| !matches!(e, PipelineEvent::Usage { .. }))
        .map(|e| match e {
            PipelineEvent::StageStarted { stage } => format!("start:{stage:?}"),
            PipelineEvent::StageFinished { stage } => format!("end:{stage:?}"),
            PipelineEvent::SectionStarted { id, .. } => format!("section:{id}"),
            PipelineEvent::Evaluated {
                id, cycle, passed, ..
            } => {
                format!("eval:{id}:{cycle}:{passed}")
            }
            PipelineEvent::Revised { id, cycle } => format!("revised:{id}:{cycle}"),
            PipelineEvent::SectionDone { id, passed, .. } => format!("done:{id}:{passed}"),
            other => {
                let json = serde_json::to_value(other).unwrap();
                json["type"].as_str().unwrap().to_string()
            }
        })
        .collect()
}

#[tokio::test]
async fn demo_run_emits_the_exact_event_sequence() {
    let dir = temp_dir();
    let sink = Arc::new(VecSink::new());
    let ctx = RunContext::with_sink(sink.clone());
    let llm = DemoLlm::new(Duration::ZERO);
    let style = load_profile("magazine", None).unwrap();

    let report = run_pipeline_with(&llm, &config(dir.clone(), true), &style, &ctx)
        .await
        .expect("demo run succeeds");

    let mut expected = vec![
        "run_started".to_string(),
        "start:Research".into(),
        "end:Research".into(),
        "start:Outline".into(),
        "end:Outline".into(),
        "start:OutlineReview".into(),
        "info".into(),
        "end:OutlineReview".into(),
        "outline_ready".into(),
        "start:Sections".into(),
    ];
    for id in ["sec_01", "sec_02", "sec_03"] {
        expected.extend([
            format!("section:{id}"),
            "drafted".into(),
            format!("eval:{id}:1:false"),
            format!("revised:{id}:1"),
            format!("eval:{id}:2:true"),
            format!("done:{id}:true"),
        ]);
    }
    expected.extend([
        "end:Sections".to_string(),
        "start:Assemble".into(),
        "end:Assemble".into(),
        "finished".into(),
    ]);
    assert_eq!(names(&sink.events()), expected);

    // Usage ticks arrive after model calls and only grow.
    let calls: Vec<u64> = sink
        .events()
        .iter()
        .filter_map(|e| match e {
            PipelineEvent::Usage { calls, .. } => Some(*calls),
            _ => None,
        })
        .collect();
    assert!(!calls.is_empty());
    assert!(calls.windows(2).all(|w| w[0] <= w[1]));

    // Every version is archived, and the final text carries its own scores.
    assert!(dir.join("revisions/sec_01-v1.md").exists());
    assert!(dir.join("revisions/sec_01-v2.md").exists());
    let state = read_state(&dir);
    assert_eq!(state.status, Some(RunStatus::Complete));
    assert_eq!(state.seed.as_deref(), Some("Why walking matters"));
    assert!(state.created_unix.is_some());
    assert!(state.sections.iter().all(|s| s.scores.accuracy > 8.0));
    assert_eq!(report.sections.len(), 3);
    std::fs::remove_dir_all(&dir).ok();
}

#[tokio::test]
async fn cancel_mid_section_keeps_files_and_records_cancelled() {
    let dir = temp_dir();
    let ctx_cell: Arc<std::sync::OnceLock<RunContext>> = Arc::new(std::sync::OnceLock::new());
    let cell = ctx_cell.clone();
    let events = Arc::new(VecSink::new());
    let recorder = events.clone();
    let sink = Arc::new(FnSink(move |event: PipelineEvent| {
        // Cancel while the second section is being drafted.
        if let PipelineEvent::SectionStarted { index: 2, .. } = &event {
            if let Some(ctx) = cell.get() {
                ctx.cancel.cancel();
            }
        }
        autoessay_pipeline::EventSink::emit(recorder.as_ref(), event);
    }));
    let ctx = RunContext::with_sink(sink);
    ctx_cell.set(ctx.clone()).unwrap();

    let llm = DemoLlm::new(Duration::from_millis(20));
    let style = load_profile("magazine", None).unwrap();
    let started = std::time::Instant::now();
    let result = run_pipeline_with(&llm, &config(dir.clone(), false), &style, &ctx).await;

    assert!(
        matches!(result, Err(PipelineError::Cancelled)),
        "{result:?}"
    );
    assert!(started.elapsed() < Duration::from_secs(5));
    // Work already paid for is still on disk.
    assert!(dir.join("research.md").exists());
    assert!(dir.join("outline.md").exists());
    assert!(dir.join("sections/sec_01.md").exists());
    assert!(!dir.join("essay.md").exists());
    let state = read_state(&dir);
    assert_eq!(state.status, Some(RunStatus::Cancelled));
    assert!(matches!(
        events.events().last(),
        Some(PipelineEvent::Cancelled {
            stage: Some(Stage::Sections)
        })
    ));
    std::fs::remove_dir_all(&dir).ok();
}

/// A model that never answers, to prove cancel interrupts a call in flight.
struct HangingLlm;

impl LlmClient for HangingLlm {
    async fn chat(&self, _request: ChatRequest) -> PipelineResult<LlmResponse> {
        tokio::time::sleep(Duration::from_secs(3600)).await;
        Err(PipelineError::Llm("unreachable".into()))
    }
}

#[tokio::test]
async fn cancel_interrupts_a_model_call_in_flight() {
    let dir = temp_dir();
    let ctx = RunContext::silent();
    let token = ctx.cancel.clone();
    tokio::spawn(async move {
        tokio::time::sleep(Duration::from_millis(100)).await;
        token.cancel();
    });
    let style = load_profile("magazine", None).unwrap();
    let started = std::time::Instant::now();
    let result = run_pipeline_with(&HangingLlm, &config(dir.clone(), false), &style, &ctx).await;
    assert!(matches!(result, Err(PipelineError::Cancelled)));
    assert!(
        started.elapsed() < Duration::from_secs(2),
        "cancel took too long"
    );
    assert_eq!(read_state(&dir).status, Some(RunStatus::Cancelled));
    std::fs::remove_dir_all(&dir).ok();
}

/// A mock that reports no key, like ProviderLlm with an empty environment.
struct NoKeyLlm;

impl LlmClient for NoKeyLlm {
    async fn chat(&self, _request: ChatRequest) -> PipelineResult<LlmResponse> {
        Err(PipelineError::Llm("should not be called".into()))
    }
    fn missing_credentials(&self) -> Option<String> {
        Some("set OPENROUTER_API_KEY".into())
    }
}

#[tokio::test]
async fn missing_key_fails_before_the_project_folder_is_created() {
    let dir = temp_dir();
    let style = load_profile("magazine", None).unwrap();
    let result = run_pipeline_with(
        &NoKeyLlm,
        &config(dir.clone(), false),
        &style,
        &RunContext::silent(),
    )
    .await;
    assert!(matches!(result, Err(PipelineError::MissingKey(_))));
    assert!(!dir.exists(), "no empty folder is left behind");
}

#[test]
fn real_provider_without_a_key_reports_missing_credentials() {
    let registry =
        autoessay_providers::ProviderRegistry::from_env(std::collections::HashMap::new()).unwrap();
    let llm = autoessay_pipeline::ProviderLlm::from_registry(registry);
    let missing = llm.missing_credentials().expect("no key in an empty env");
    assert!(missing.contains("OPENROUTER_API_KEY"));
}

#[tokio::test]
async fn a_failed_stage_is_recorded_in_state() {
    let dir = temp_dir();
    // Research succeeds, the outline has no sections, so the outline stage fails.
    let llm = MockLlm::sequence(vec!["## Notes\nnothing".into(), "no sections".into()]);
    let sink = Arc::new(VecSink::new());
    let style = load_profile("magazine", None).unwrap();
    let result = run_pipeline_with(
        &llm,
        &config(dir.clone(), false),
        &style,
        &RunContext::with_sink(sink.clone()),
    )
    .await;
    assert!(result.is_err());
    let state = read_state(&dir);
    assert_eq!(state.status, Some(RunStatus::Failed));
    assert_eq!(state.failed_stage.as_deref(), Some("outline"));
    assert!(state.error.unwrap().contains("no numbered sections"));
    assert!(matches!(
        sink.events().last(),
        Some(PipelineEvent::Failed {
            stage: Some(Stage::Outline),
            ..
        })
    ));
    std::fs::remove_dir_all(&dir).ok();
}

#[test]
fn stdout_sink_prints_the_same_lines_as_before() {
    let line = |e: PipelineEvent| StdoutSink::line_for(&e);
    assert_eq!(
        line(PipelineEvent::StageStarted {
            stage: Stage::Research
        })
        .as_deref(),
        Some("Phase 1: Research")
    );
    assert_eq!(
        line(PipelineEvent::StageStarted {
            stage: Stage::OutlineReview
        })
        .as_deref(),
        Some("Phase 1c: Outline review")
    );
    assert_eq!(
        line(PipelineEvent::SectionStarted {
            id: "sec_02".into(),
            title: "Streets".into(),
            index: 2,
            total: 3
        })
        .as_deref(),
        Some("Phase 2-4: Section sec_02 — Streets")
    );
    // New events stay silent in the CLI.
    assert_eq!(
        line(PipelineEvent::Revised {
            id: "x".into(),
            cycle: 1
        }),
        None
    );
    assert_eq!(
        line(PipelineEvent::StageStarted {
            stage: Stage::Sections
        }),
        None
    );
}

#[test]
fn events_serialize_with_a_type_tag() {
    let json = serde_json::to_value(PipelineEvent::SectionStarted {
        id: "sec_01".into(),
        title: "One".into(),
        index: 1,
        total: 3,
    })
    .unwrap();
    assert_eq!(json["type"], "section_started");
    assert_eq!(json["index"], 1);
    let stage = serde_json::to_value(PipelineEvent::StageStarted {
        stage: Stage::VerifySources,
    })
    .unwrap();
    assert_eq!(stage["stage"], "verify_sources");
}
