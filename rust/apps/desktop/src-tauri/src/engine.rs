//! The glue between the app and `autoessay-pipeline`: which model client a
//! run uses, the one-job-at-a-time registry, and the jobs themselves. Nothing
//! here depends on Tauri, so it is tested directly.

use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use autoessay_core::{EvaluationResult, SectionState};
use autoessay_pipeline::demo::DemoLlm;
use autoessay_pipeline::orchestrator::{
    evaluate_project_section, revise_project_section, run_pipeline_with,
};
use autoessay_pipeline::phases::{propose_prompt_improvements, render_panel, run_reader_panel};
use autoessay_pipeline::preflight::{preflight, unique_project_dir, RunInput};
use autoessay_pipeline::project::{
    is_project_dir, project_context, read_project_essay, read_state, reassemble, record_evaluation,
    resolve_style, valid_section_id,
};
use autoessay_pipeline::styles::load_profile;
use autoessay_pipeline::{
    CancellationToken, ChatRequest, EventSink, LlmClient, LlmResponse, ObservedLlm, PipelineEvent,
    PipelineResult, ProviderLlm, Route, RunContext, UsageTotals,
};
use autoessay_providers::ProviderRegistry;
use serde::Serialize;

use crate::error::{AppError, AppResult};
use crate::keys::ResolvedKey;
use crate::settings::Settings;

/// How long the demo model pauses before each answer, so the Run screen
/// moves at a watchable pace.
pub const DEMO_DELAY: Duration = Duration::from_millis(350);

/// The model client a job uses: OpenRouter, or the built-in demo.
pub enum DesktopLlm {
    Provider(Box<ProviderLlm>),
    Demo(DemoLlm),
}

impl LlmClient for DesktopLlm {
    async fn chat(&self, request: ChatRequest) -> PipelineResult<LlmResponse> {
        match self {
            DesktopLlm::Provider(llm) => llm.chat(request).await,
            DesktopLlm::Demo(llm) => llm.chat(request).await,
        }
    }

    fn route_for_role(&self, role: &str) -> Option<Route> {
        match self {
            DesktopLlm::Provider(llm) => llm.route_for_role(role),
            DesktopLlm::Demo(llm) => llm.route_for_role(role),
        }
    }

    fn usage_totals(&self) -> UsageTotals {
        match self {
            DesktopLlm::Provider(llm) => llm.usage_totals(),
            DesktopLlm::Demo(llm) => llm.usage_totals(),
        }
    }

    fn reset_usage(&self) {
        match self {
            DesktopLlm::Provider(llm) => llm.reset_usage(),
            DesktopLlm::Demo(llm) => llm.reset_usage(),
        }
    }

    fn missing_credentials(&self) -> Option<String> {
        match self {
            DesktopLlm::Provider(llm) => llm.missing_credentials(),
            DesktopLlm::Demo(llm) => llm.missing_credentials(),
        }
    }
}

/// The provider registry with the key injected and Settings' model choices
/// applied. The key goes only into the registry's own environment map, never
/// into the process environment.
pub fn build_registry(key: &ResolvedKey, settings: &Settings) -> AppResult<ProviderRegistry> {
    let mut registry = ProviderRegistry::load_with_env(key.env_map())
        .map_err(|e| AppError::internal(format!("could not load the model settings: {e}")))?;
    if let Some(openrouter) = registry.providers.get_mut("openrouter") {
        for (tier, model) in [
            ("fast", &settings.writer_model),
            ("smart", &settings.editor_model),
            ("judge", &settings.judge_model),
        ] {
            if let Some(model) = model {
                openrouter.models.insert(tier.to_string(), model.clone());
            }
        }
    }
    Ok(registry)
}

/// The models providers.yaml names, for Settings' placeholders.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize)]
pub struct DefaultModels {
    pub writer: Option<String>,
    pub editor: Option<String>,
    pub judge: Option<String>,
}

pub fn default_models() -> DefaultModels {
    let Ok(registry) = ProviderRegistry::load_with_env(Default::default()) else {
        return DefaultModels::default();
    };
    let Some(openrouter) = registry.providers.get("openrouter") else {
        return DefaultModels::default();
    };
    DefaultModels {
        writer: openrouter.models.get("fast").cloned(),
        editor: openrouter.models.get("smart").cloned(),
        judge: openrouter.models.get("judge").cloned(),
    }
}

/// Build the client for a job from the key and Settings.
pub fn build_llm(key: &ResolvedKey, settings: &Settings) -> AppResult<DesktopLlm> {
    if settings.demo_mode {
        return Ok(DesktopLlm::Demo(DemoLlm::new(DEMO_DELAY)));
    }
    let registry = build_registry(key, settings)?;
    Ok(DesktopLlm::Provider(Box::new(ProviderLlm::from_registry(
        registry,
    ))))
}

// ---------------------------------------------------------------------------
// One job at a time
// ---------------------------------------------------------------------------

/// What kind of job is running.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum JobKind {
    Run,
    Evaluate,
    Revise,
    Panel,
    Improve,
}

/// The job that is running now, as the window sees it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct ActiveJob {
    pub id: u64,
    pub kind: JobKind,
    pub project_dir: String,
    pub section: Option<String>,
    pub started_unix: u64,
}

struct Slot {
    job: ActiveJob,
    cancel: CancellationToken,
}

/// Holds the single active job and its cancel token.
#[derive(Default)]
pub struct JobRegistry {
    inner: Mutex<(u64, Option<Slot>)>,
}

/// Releases the registry slot when a job ends, however it ends.
pub struct JobGuard {
    registry: Arc<JobRegistry>,
    id: u64,
    pub cancel: CancellationToken,
    pub job: ActiveJob,
}

impl Drop for JobGuard {
    fn drop(&mut self) {
        self.registry.finish(self.id);
    }
}

impl JobRegistry {
    /// Claim the slot for a new job, or say what is already running.
    pub fn begin(
        self: &Arc<Self>,
        kind: JobKind,
        project_dir: &Path,
        section: Option<&str>,
    ) -> AppResult<JobGuard> {
        let mut inner = self
            .inner
            .lock()
            .map_err(|_| AppError::internal("job registry lock poisoned"))?;
        if let Some(slot) = &inner.1 {
            return Err(AppError::Busy {
                message: format!(
                    "Another job is still running in {}. Wait for it or cancel it first.",
                    slot.job.project_dir
                ),
            });
        }
        inner.0 += 1;
        let job = ActiveJob {
            id: inner.0,
            kind,
            project_dir: project_dir.display().to_string(),
            section: section.map(str::to_string),
            started_unix: autoessay_pipeline::orchestrator::unix_now(),
        };
        let cancel = CancellationToken::new();
        inner.1 = Some(Slot {
            job: job.clone(),
            cancel: cancel.clone(),
        });
        Ok(JobGuard {
            registry: Arc::clone(self),
            id: job.id,
            cancel,
            job,
        })
    }

    /// The running job, if any.
    pub fn active(&self) -> Option<ActiveJob> {
        self.inner
            .lock()
            .ok()
            .and_then(|inner| inner.1.as_ref().map(|slot| slot.job.clone()))
    }

    /// Cancel the job with this id (or any job when `id` is `None`).
    /// Returns whether something was cancelled.
    pub fn cancel(&self, id: Option<u64>) -> bool {
        let Ok(inner) = self.inner.lock() else {
            return false;
        };
        match &inner.1 {
            Some(slot) if id.is_none_or(|id| id == slot.job.id) => {
                slot.cancel.cancel();
                true
            }
            _ => false,
        }
    }

    fn finish(&self, id: u64) {
        if let Ok(mut inner) = self.inner.lock() {
            if inner.1.as_ref().is_some_and(|slot| slot.job.id == id) {
                inner.1 = None;
            }
        }
    }
}

// ---------------------------------------------------------------------------
// Paths from the window
// ---------------------------------------------------------------------------

/// Accept a folder from the window only if it is an existing project folder.
pub fn project_dir_arg(dir: &str) -> AppResult<PathBuf> {
    let path = PathBuf::from(dir);
    let canonical = path
        .canonicalize()
        .map_err(|e| AppError::io(Some(&path), e))?;
    if !is_project_dir(&canonical) {
        return Err(AppError::invalid(
            format!("{dir} is not an autoessay project folder."),
            None,
        ));
    }
    Ok(canonical)
}

/// Accept a section id only in the `sec_NN` form.
pub fn section_arg(id: &str) -> AppResult<String> {
    if valid_section_id(id) {
        Ok(id.to_string())
    } else {
        Err(AppError::invalid(format!("unknown section {id}"), None))
    }
}

/// Whether `dir` sits inside `root` (both resolved on disk).
pub fn is_inside(dir: &Path, root: &Path) -> bool {
    match (dir.canonicalize(), root.canonicalize()) {
        (Ok(dir), Ok(root)) => dir != root && dir.starts_with(root),
        _ => false,
    }
}

// ---------------------------------------------------------------------------
// Jobs
// ---------------------------------------------------------------------------

/// The folder a new essay will be written to.
pub fn new_project_dir(settings: &Settings, input: &RunInput) -> PathBuf {
    unique_project_dir(&settings.projects_root(), &input.seed)
}

/// Write a whole essay. Checks the input again first, so a run never starts
/// on a problem the form missed.
pub async fn run_essay(
    llm: &DesktopLlm,
    input: &RunInput,
    project_dir: &Path,
    settings: &Settings,
    sink: Arc<dyn EventSink>,
    cancel: CancellationToken,
) -> AppResult<autoessay_pipeline::orchestrator::PipelineReport> {
    let problems = preflight(llm, input, project_dir, None);
    if let Some(problem) = problems.first() {
        return Err(match problem.code {
            autoessay_pipeline::preflight::ProblemCode::MissingKey => AppError::MissingKey {
                message: problem.message.clone(),
            },
            _ => AppError::invalid(problem.message.clone(), Some(&problem.field)),
        });
    }
    let style = load_profile(&input.profile, None)?;
    let mut config = input.to_config(project_dir.to_path_buf(), false);
    config.crossref_email = settings.crossref_email.clone();
    llm.reset_usage();
    let ctx = RunContext { sink, cancel };
    Ok(run_pipeline_with(llm, &config, &style, &ctx).await?)
}

/// Score one section and record the result in state.json.
pub async fn evaluate_one(
    llm: &DesktopLlm,
    project_dir: &Path,
    section: &str,
    sink: Arc<dyn EventSink>,
    cancel: CancellationToken,
) -> AppResult<(EvaluationResult, SectionState)> {
    if let Some(message) = llm.missing_credentials() {
        return Err(AppError::MissingKey { message });
    }
    let style = resolve_style(None, project_dir)?;
    let ctx = RunContext { sink, cancel };
    let observed = ObservedLlm::new(llm, &ctx);
    ctx.info(format!("Scoring {section}"));
    let evaluation = evaluate_project_section(&observed, project_dir, section, &style).await?;
    let state = record_evaluation(project_dir, section, &evaluation)?;
    Ok((evaluation, state))
}

/// Rewrite one section with the user's feedback, then rebuild essay.md.
pub async fn revise_one(
    llm: &DesktopLlm,
    project_dir: &Path,
    section: &str,
    feedback: &str,
    sink: Arc<dyn EventSink>,
    cancel: CancellationToken,
) -> AppResult<String> {
    if let Some(message) = llm.missing_credentials() {
        return Err(AppError::MissingKey { message });
    }
    let style = resolve_style(None, project_dir)?;
    let ctx = RunContext { sink, cancel };
    let observed = ObservedLlm::new(llm, &ctx);
    ctx.info(format!("Revising {section}"));
    let report = revise_project_section(&observed, project_dir, section, feedback, &style).await?;
    if let Some(mut state) = read_state(project_dir) {
        reassemble(project_dir, &mut state)?;
    }
    ctx.emit(PipelineEvent::Revised {
        id: section.to_string(),
        cycle: 1,
    });
    Ok(report.final_text)
}

/// Run the reader panel and save panel.md.
pub async fn panel(
    llm: &DesktopLlm,
    project_dir: &Path,
    sink: Arc<dyn EventSink>,
    cancel: CancellationToken,
) -> AppResult<String> {
    if let Some(message) = llm.missing_credentials() {
        return Err(AppError::MissingKey { message });
    }
    let style = resolve_style(None, project_dir)?;
    let essay = read_project_essay(project_dir)?;
    let ctx = RunContext { sink, cancel };
    let observed = ObservedLlm::new(llm, &ctx);
    ctx.info("Asking the reader panel");
    let reviews = run_reader_panel(&observed, &essay, &style).await?;
    let markdown = render_panel(&reviews);
    let path = project_dir.join("panel.md");
    std::fs::write(&path, &markdown).map_err(|e| AppError::io(Some(&path), e))?;
    Ok(markdown)
}

/// Propose prompt improvements and save improvements.md.
pub async fn improve(
    llm: &DesktopLlm,
    project_dir: &Path,
    sink: Arc<dyn EventSink>,
    cancel: CancellationToken,
) -> AppResult<String> {
    if let Some(message) = llm.missing_credentials() {
        return Err(AppError::MissingKey { message });
    }
    let style = resolve_style(None, project_dir)?;
    let context = project_context(project_dir)?;
    let ctx = RunContext { sink, cancel };
    let observed = ObservedLlm::new(llm, &ctx);
    ctx.info("Proposing prompt improvements");
    let proposal = propose_prompt_improvements(&observed, &context, &style).await?;
    let path = project_dir.join("improvements.md");
    std::fs::write(&path, &proposal).map_err(|e| AppError::io(Some(&path), e))?;
    Ok(proposal)
}

#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]
mod tests {
    use std::collections::HashMap;

    use autoessay_core::RunStatus;
    use autoessay_pipeline::project::{list_projects, load_project};
    use autoessay_pipeline::VecSink;

    use super::*;
    use crate::keys::{resolve_key, MemoryKeyStore};

    fn temp_root(tag: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!(
            "autoessay-desktop-{tag}-{}-{}",
            std::process::id(),
            autoessay_pipeline::orchestrator::unix_now()
        ));
        let _ = std::fs::create_dir_all(&dir);
        dir
    }

    fn input() -> RunInput {
        RunInput {
            seed: "Why walking matters".into(),
            notes: None,
            profile: "magazine".into(),
            audience: 3,
            target_words: 900,
            max_cycles: 2,
            verify_sources: false,
            outline_review: true,
            double_judge: false,
        }
    }

    fn fast_demo() -> DesktopLlm {
        DesktopLlm::Demo(DemoLlm::new(Duration::ZERO))
    }

    fn no_key() -> ResolvedKey {
        resolve_key(&MemoryKeyStore::default(), &HashMap::new(), None)
    }

    #[test]
    fn registry_allows_one_job_and_frees_the_slot() {
        let registry = Arc::new(JobRegistry::default());
        let dir = PathBuf::from("/tmp/x");
        let first = registry.begin(JobKind::Run, &dir, None);
        assert!(first.is_ok());
        assert!(matches!(
            registry.begin(JobKind::Evaluate, &dir, Some("sec_01")),
            Err(AppError::Busy { .. })
        ));
        assert_eq!(registry.active().map(|j| j.kind), Some(JobKind::Run));
        let first = first.ok();
        let id = first.as_ref().map(|g| g.job.id);
        assert!(!registry.cancel(Some(999)));
        assert!(registry.cancel(id));
        assert!(first.as_ref().is_some_and(|g| g.cancel.is_cancelled()));
        drop(first);
        assert!(registry.active().is_none());
        assert!(registry.begin(JobKind::Panel, &dir, None).is_ok());
    }

    #[test]
    fn settings_models_override_providers_yaml_and_the_key_stays_in_the_map() {
        let settings = Settings {
            writer_model: Some("test/writer".into()),
            editor_model: Some("test/editor".into()),
            ..Settings::default()
        };
        let registry = build_registry(&no_key(), &settings);
        let Ok(registry) = registry else {
            panic!("registry did not load");
        };
        let openrouter = registry.providers.get("openrouter");
        assert_eq!(
            openrouter
                .and_then(|p| p.models.get("fast"))
                .map(String::as_str),
            Some("test/writer")
        );
        assert!(registry.available().is_empty());
    }

    #[test]
    fn a_real_client_without_a_key_reports_it() {
        let llm = build_llm(&no_key(), &Settings::default());
        assert!(matches!(llm, Ok(ref l) if l.missing_credentials().is_some()));
        let demo = build_llm(
            &no_key(),
            &Settings {
                demo_mode: true,
                ..Settings::default()
            },
        );
        assert!(matches!(demo, Ok(ref l) if l.missing_credentials().is_none()));
    }

    #[tokio::test]
    async fn a_demo_essay_runs_end_to_end_and_lists() {
        let root = temp_root("run");
        let settings = Settings {
            projects_dir: Some(root.display().to_string()),
            demo_mode: true,
            ..Settings::default()
        };
        let dir = new_project_dir(&settings, &input());
        let sink = Arc::new(VecSink::new());
        let report = run_essay(
            &fast_demo(),
            &input(),
            &dir,
            &settings,
            sink.clone(),
            CancellationToken::new(),
        )
        .await;
        assert!(report.is_ok(), "{report:?}");
        assert!(matches!(
            sink.events().last(),
            Some(PipelineEvent::Finished { .. })
        ));
        let rows = list_projects(&root);
        assert_eq!(rows.len(), 1);
        assert_eq!(rows[0].status, "complete");

        // Section jobs on the finished project.
        let dir = project_dir_arg(&dir.display().to_string());
        let Ok(dir) = dir else {
            panic!("project folder not accepted");
        };
        let scored = evaluate_one(
            &fast_demo(),
            &dir,
            "sec_01",
            Arc::new(VecSink::new()),
            CancellationToken::new(),
        )
        .await;
        assert!(scored.is_ok(), "{scored:?}");
        let revised = revise_one(
            &fast_demo(),
            &dir,
            "sec_02",
            "Shorter, please.",
            Arc::new(VecSink::new()),
            CancellationToken::new(),
        )
        .await;
        assert!(matches!(revised, Ok(ref text) if text.starts_with("## ")));
        let detail = load_project(&dir);
        assert!(
            matches!(detail, Ok(ref d) if d.state.as_ref().is_some_and(|s| s.sections[1].edited))
        );
        let panel_md = panel(
            &fast_demo(),
            &dir,
            Arc::new(VecSink::new()),
            CancellationToken::new(),
        )
        .await;
        assert!(panel_md.is_ok_and(|m| !m.is_empty()));
        assert!(dir.join("panel.md").is_file());
    }

    #[tokio::test]
    async fn a_run_with_a_problem_never_starts() {
        let root = temp_root("bad");
        let settings = Settings {
            projects_dir: Some(root.display().to_string()),
            ..Settings::default()
        };
        let llm = build_llm(&no_key(), &settings);
        let Ok(llm) = llm else {
            panic!("client did not build");
        };
        let dir = new_project_dir(&settings, &input());
        let result = run_essay(
            &llm,
            &input(),
            &dir,
            &settings,
            Arc::new(VecSink::new()),
            CancellationToken::new(),
        )
        .await;
        assert!(matches!(result, Err(AppError::MissingKey { .. })));
        assert!(!dir.exists());
    }

    #[tokio::test]
    async fn cancelling_keeps_files_and_marks_the_project() {
        let root = temp_root("cancel");
        let settings = Settings {
            projects_dir: Some(root.display().to_string()),
            ..Settings::default()
        };
        let dir = new_project_dir(&settings, &input());
        let cancel = CancellationToken::new();
        let trip = cancel.clone();
        let sink = Arc::new(autoessay_pipeline::FnSink(move |event: PipelineEvent| {
            if matches!(event, PipelineEvent::SectionStarted { index: 2, .. }) {
                trip.cancel();
            }
        }));
        let llm = DesktopLlm::Demo(DemoLlm::new(Duration::from_millis(5)));
        let result = run_essay(&llm, &input(), &dir, &settings, sink, cancel).await;
        assert!(matches!(result, Err(AppError::Cancelled)));
        let state = read_state(&dir);
        assert_eq!(state.and_then(|s| s.status), Some(RunStatus::Cancelled));
        assert!(dir.join("sections/sec_01.md").is_file());
    }

    #[test]
    fn paths_from_the_window_are_checked() {
        let root = temp_root("paths");
        assert!(project_dir_arg(&root.display().to_string()).is_err());
        assert!(project_dir_arg("/definitely/not/here").is_err());
        assert!(section_arg("sec_01").is_ok());
        assert!(section_arg("../state").is_err());
        let inner = root.join("a");
        let _ = std::fs::create_dir_all(&inner);
        assert!(is_inside(&inner, &root));
        assert!(!is_inside(&root, &root));
        assert!(!is_inside(&root, &inner));
    }
}
