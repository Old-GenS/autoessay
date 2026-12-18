//! Every command the window can call. Each one is listed in `build.rs` and
//! granted in `capabilities/default.json`; nothing else is reachable.
//!
//! There is deliberately no command that returns the API key.

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use autoessay_core::{EvaluationResult, SectionState};
use autoessay_pipeline::export::{export_essay as write_export, ExportFormat};
use autoessay_pipeline::preflight::{self, Problem, ProblemCode, RunInput, RunPlan};
use autoessay_pipeline::project::{self, ProjectDetail, ProjectSummary};
use autoessay_pipeline::styles::{list_profiles, load_profile};
use autoessay_pipeline::{EventSink, PipelineEvent};
use serde::{Deserialize, Serialize};
use tauri::ipc::Channel;
use tauri::{AppHandle, Emitter, State};

use crate::engine::{self, ActiveJob, DefaultModels, JobGuard, JobKind, JobRegistry};
use crate::error::{AppError, AppResult};
use crate::keys::{self, KeyStatus, KeyStore, ResolvedKey};
use crate::settings::{self, Settings};

/// Shared app state, managed by Tauri.
pub struct AppState {
    pub settings_path: PathBuf,
    pub settings: Mutex<Settings>,
    pub keys: Arc<dyn KeyStore>,
    pub jobs: Arc<JobRegistry>,
    /// `.env` files read as the last key source, first found wins: one in
    /// the app's config folder (for machines with no usable keyring), then
    /// one in the working folder (for developers).
    pub dotenv: Vec<PathBuf>,
}

impl AppState {
    pub fn new(settings_path: PathBuf, keys: Arc<dyn KeyStore>) -> Self {
        let settings = settings::load(&settings_path);
        let mut dotenv = Vec::new();
        if let Some(dir) = settings_path.parent() {
            dotenv.push(dir.join(".env"));
        }
        if let Ok(dir) = std::env::current_dir() {
            dotenv.push(dir.join(".env"));
        }
        AppState {
            settings_path,
            settings: Mutex::new(settings),
            keys,
            jobs: Arc::new(JobRegistry::default()),
            dotenv,
        }
    }

    fn settings(&self) -> Settings {
        self.settings.lock().map(|s| s.clone()).unwrap_or_default()
    }

    fn resolved_key(&self) -> ResolvedKey {
        let env: HashMap<String, String> = std::env::var(keys::ENV_KEY)
            .ok()
            .map(|v| HashMap::from([(keys::ENV_KEY.to_string(), v)]))
            .unwrap_or_default();
        let dotenv = self.dotenv.iter().find(|p| p.is_file());
        keys::resolve_key(self.keys.as_ref(), &env, dotenv.map(PathBuf::as_path))
    }

    fn key_status(&self) -> KeyStatus {
        let mut status = self.resolved_key().status();
        status.env_file = self.dotenv.first().map(|p| p.display().to_string());
        status
    }

    fn llm(&self) -> AppResult<engine::DesktopLlm> {
        engine::build_llm(&self.resolved_key(), &self.settings())
    }

    /// Refuse to touch a project while a job is writing to it.
    fn ensure_idle(&self, dir: &Path) -> AppResult<()> {
        if let Some(job) = self.jobs.active() {
            if Path::new(&job.project_dir) == dir {
                return Err(AppError::Busy {
                    message:
                        "This project is being worked on. Wait for the job to finish or cancel it."
                            .into(),
                });
            }
        }
        Ok(())
    }
}

/// Sent to the whole app whenever a job starts or ends, so the sidebar can
/// show a running job when its screen is closed.
#[derive(Debug, Clone, Serialize)]
pub struct RunStatusEvent {
    /// The job now running, or `None` when it ended.
    pub job: Option<ActiveJob>,
    /// How the job ended: `finished`, `failed` or `cancelled`.
    pub outcome: Option<String>,
    pub kind: JobKind,
    pub project_dir: String,
}

pub const RUN_STATUS_EVENT: &str = "run-status";
pub const CLOSE_REQUESTED_EVENT: &str = "close-requested";

/// Forwards pipeline events to the window's channel and remembers whether a
/// final event went out.
struct ChannelSink {
    channel: Channel<PipelineEvent>,
    ended: AtomicBool,
}

impl EventSink for ChannelSink {
    fn emit(&self, event: PipelineEvent) {
        if matches!(
            event,
            PipelineEvent::Finished { .. }
                | PipelineEvent::Failed { .. }
                | PipelineEvent::Cancelled { .. }
        ) {
            self.ended.store(true, Ordering::SeqCst);
        }
        // A closed window drops events; the files on disk still record the run.
        let _ = self.channel.send(event);
    }
}

impl ChannelSink {
    fn new(channel: Channel<PipelineEvent>) -> Arc<Self> {
        Arc::new(ChannelSink {
            channel,
            ended: AtomicBool::new(false),
        })
    }

    /// Send the final event for an error the pipeline did not report itself.
    fn finish_with(&self, error: &AppError) {
        if self.ended.load(Ordering::SeqCst) {
            return;
        }
        let event = match error {
            AppError::Cancelled => PipelineEvent::Cancelled { stage: None },
            other => PipelineEvent::Failed {
                stage: None,
                message: other.to_string(),
            },
        };
        self.emit(event);
    }
}

fn outcome<T>(result: &AppResult<T>) -> &'static str {
    match result {
        Ok(_) => "finished",
        Err(AppError::Cancelled) => "cancelled",
        Err(_) => "failed",
    }
}

fn announce(app: &AppHandle, guard: &JobGuard, ended: Option<&str>) {
    let _ = app.emit(
        RUN_STATUS_EVENT,
        RunStatusEvent {
            job: ended.is_none().then(|| guard.job.clone()),
            outcome: ended.map(str::to_string),
            kind: guard.job.kind,
            project_dir: guard.job.project_dir.clone(),
        },
    );
}

// ---------------------------------------------------------------------------
// Styles, plan and pre-run check
// ---------------------------------------------------------------------------

/// A style profile card for the New essay form.
#[derive(Debug, Clone, Serialize)]
pub struct StyleInfo {
    pub name: String,
    pub use_case: String,
    pub key_traits: Vec<String>,
    pub thresholds: Thresholds,
}

/// The pass line for each score; `None` means the style doesn't score it.
#[derive(Debug, Clone, Serialize)]
pub struct Thresholds {
    pub accuracy: Option<f64>,
    pub coherence: f64,
    pub style: f64,
    pub source_integrity: Option<f64>,
}

#[tauri::command]
pub fn list_styles() -> Vec<StyleInfo> {
    list_profiles(None)
        .into_iter()
        .filter_map(|name| load_profile(&name, None).ok())
        .map(|p| StyleInfo {
            name: p.name,
            use_case: p.use_case,
            key_traits: p.key_traits,
            thresholds: Thresholds {
                accuracy: p.accuracy_threshold,
                coherence: p.coherence_threshold,
                style: p.style_threshold,
                source_integrity: p.source_integrity_threshold,
            },
        })
        .collect()
}

/// Which configured model a role uses, for the plan when no key is set yet.
fn configured_model(role: &str, settings: &Settings, defaults: &DefaultModels) -> Option<String> {
    match role {
        "drafting" | "revision" | "tightening" => settings
            .writer_model
            .clone()
            .or_else(|| defaults.writer.clone()),
        "judge" => settings
            .judge_model
            .clone()
            .or_else(|| defaults.judge.clone()),
        _ => settings
            .editor_model
            .clone()
            .or_else(|| defaults.editor.clone()),
    }
}

#[tauri::command]
pub fn plan_run(state: State<'_, AppState>, input: RunInput) -> AppResult<RunPlan> {
    let settings = state.settings();
    let llm = state.llm()?;
    let dir = engine::new_project_dir(&settings, &input);
    let mut plan = preflight::plan_run(&llm, &input, &dir, None);
    let defaults = engine::default_models();
    for route in &mut plan.models {
        if route.model.is_none() {
            route.model = configured_model(&route.role, &settings, &defaults);
        }
    }
    Ok(plan)
}

#[tauri::command]
pub fn preflight(state: State<'_, AppState>, input: RunInput) -> AppResult<Vec<Problem>> {
    let settings = state.settings();
    let llm = state.llm()?;
    let dir = engine::new_project_dir(&settings, &input);
    Ok(preflight::preflight(&llm, &input, &dir, None))
}

// ---------------------------------------------------------------------------
// Runs
// ---------------------------------------------------------------------------

#[tauri::command]
pub fn start_run(
    app: AppHandle,
    state: State<'_, AppState>,
    input: RunInput,
    on_event: Channel<PipelineEvent>,
) -> AppResult<ActiveJob> {
    let settings = state.settings();
    let llm = state.llm()?;
    let dir = engine::new_project_dir(&settings, &input);
    let problems = preflight::preflight(&llm, &input, &dir, None);
    if let Some(problem) = problems.first() {
        return Err(match problem.code {
            ProblemCode::MissingKey => AppError::MissingKey {
                message: problem.message.clone(),
            },
            _ => AppError::invalid(problem.message.clone(), Some(&problem.field)),
        });
    }
    let guard = state.jobs.begin(JobKind::Run, &dir, None)?;
    let job = guard.job.clone();
    announce(&app, &guard, None);
    let sink = ChannelSink::new(on_event);
    tauri::async_runtime::spawn(async move {
        let cancel = guard.cancel.clone();
        let result = engine::run_essay(&llm, &input, &dir, &settings, sink.clone(), cancel).await;
        if let Err(error) = &result {
            sink.finish_with(error);
        }
        announce(&app, &guard, Some(outcome(&result)));
        drop(guard);
    });
    Ok(job)
}

#[tauri::command]
pub fn cancel_run(state: State<'_, AppState>, id: Option<u64>) -> bool {
    state.jobs.cancel(id)
}

#[tauri::command]
pub fn active_run(state: State<'_, AppState>) -> Option<ActiveJob> {
    state.jobs.active()
}

// ---------------------------------------------------------------------------
// Projects
// ---------------------------------------------------------------------------

#[tauri::command]
pub fn list_projects(state: State<'_, AppState>) -> Vec<ProjectSummary> {
    project::list_projects(&state.settings().projects_root())
}

#[tauri::command]
pub fn load_project(dir: String) -> AppResult<ProjectDetail> {
    let dir = engine::project_dir_arg(&dir)?;
    Ok(project::load_project(&dir)?)
}

#[tauri::command]
pub fn read_revision(dir: String, section: String, version: u32) -> AppResult<String> {
    let dir = engine::project_dir_arg(&dir)?;
    let section = engine::section_arg(&section)?;
    Ok(project::read_revision(&dir, &section, version)?)
}

#[tauri::command]
pub fn save_section(
    state: State<'_, AppState>,
    dir: String,
    section: String,
    text: String,
) -> AppResult<SectionState> {
    let dir = engine::project_dir_arg(&dir)?;
    let section = engine::section_arg(&section)?;
    state.ensure_idle(&dir)?;
    if text.trim().is_empty() {
        return Err(AppError::invalid("A section can't be empty.", Some("text")));
    }
    Ok(project::save_section(&dir, &section, &text)?)
}

/// Run one section or project job in the job slot and report it like a run.
async fn section_job<T, F, Fut>(
    app: &AppHandle,
    state: &AppState,
    kind: JobKind,
    dir: &Path,
    section: Option<&str>,
    on_event: Channel<PipelineEvent>,
    job: F,
) -> AppResult<T>
where
    F: FnOnce(engine::DesktopLlm, Arc<dyn EventSink>, autoessay_pipeline::CancellationToken) -> Fut,
    Fut: std::future::Future<Output = AppResult<T>>,
{
    let llm = state.llm()?;
    let guard = state.jobs.begin(kind, dir, section)?;
    announce(app, &guard, None);
    let sink = ChannelSink::new(on_event);
    let result = job(llm, sink.clone(), guard.cancel.clone()).await;
    if let Err(error) = &result {
        sink.finish_with(error);
    }
    announce(app, &guard, Some(outcome(&result)));
    result
}

#[tauri::command]
pub async fn evaluate_section(
    app: AppHandle,
    state: State<'_, AppState>,
    dir: String,
    section: String,
    on_event: Channel<PipelineEvent>,
) -> AppResult<EvaluationResult> {
    let dir = engine::project_dir_arg(&dir)?;
    let section = engine::section_arg(&section)?;
    let job_dir = dir.clone();
    let job_section = section.clone();
    section_job(
        &app,
        &state,
        JobKind::Evaluate,
        &dir,
        Some(&section),
        on_event,
        |llm, sink, cancel| async move {
            engine::evaluate_one(&llm, &job_dir, &job_section, sink, cancel)
                .await
                .map(|(evaluation, _)| evaluation)
        },
    )
    .await
}

#[tauri::command]
pub async fn revise_section(
    app: AppHandle,
    state: State<'_, AppState>,
    dir: String,
    section: String,
    feedback: String,
    on_event: Channel<PipelineEvent>,
) -> AppResult<String> {
    let dir = engine::project_dir_arg(&dir)?;
    let section = engine::section_arg(&section)?;
    let job_dir = dir.clone();
    let job_section = section.clone();
    section_job(
        &app,
        &state,
        JobKind::Revise,
        &dir,
        Some(&section),
        on_event,
        |llm, sink, cancel| async move {
            engine::revise_one(&llm, &job_dir, &job_section, &feedback, sink, cancel).await
        },
    )
    .await
}

#[tauri::command]
pub async fn run_panel(
    app: AppHandle,
    state: State<'_, AppState>,
    dir: String,
    on_event: Channel<PipelineEvent>,
) -> AppResult<String> {
    let dir = engine::project_dir_arg(&dir)?;
    let job_dir = dir.clone();
    section_job(
        &app,
        &state,
        JobKind::Panel,
        &dir,
        None,
        on_event,
        |llm, sink, cancel| async move { engine::panel(&llm, &job_dir, sink, cancel).await },
    )
    .await
}

#[tauri::command]
pub async fn run_improve(
    app: AppHandle,
    state: State<'_, AppState>,
    dir: String,
    on_event: Channel<PipelineEvent>,
) -> AppResult<String> {
    let dir = engine::project_dir_arg(&dir)?;
    let job_dir = dir.clone();
    section_job(
        &app,
        &state,
        JobKind::Improve,
        &dir,
        None,
        on_event,
        |llm, sink, cancel| async move { engine::improve(&llm, &job_dir, sink, cancel).await },
    )
    .await
}

#[tauri::command]
pub fn export_essay(dir: String, format: ExportFormat, dest: String) -> AppResult<String> {
    let dir = engine::project_dir_arg(&dir)?;
    let dest = PathBuf::from(dest);
    let expected = match format {
        ExportFormat::Markdown => "md",
        ExportFormat::Html => "html",
    };
    let dest = if dest
        .extension()
        .is_some_and(|e| e.eq_ignore_ascii_case(expected))
    {
        dest
    } else {
        dest.with_extension(expected)
    };
    write_export(&dir, format, &dest)?;
    Ok(dest.display().to_string())
}

#[tauri::command]
pub fn delete_project(state: State<'_, AppState>, dir: String) -> AppResult<()> {
    let dir = engine::project_dir_arg(&dir)?;
    state.ensure_idle(&dir)?;
    let root = state.settings().projects_root();
    if !engine::is_inside(&dir, &root) {
        return Err(AppError::invalid(
            "Only projects inside the projects folder can be deleted from the app.",
            None,
        ));
    }
    std::fs::remove_dir_all(&dir).map_err(|e| AppError::io(Some(&dir), e))
}

// ---------------------------------------------------------------------------
// The API key
// ---------------------------------------------------------------------------

#[tauri::command]
pub fn set_api_key(state: State<'_, AppState>, key: String) -> AppResult<KeyStatus> {
    let key = keys::check_key_shape(&key).map_err(|m| AppError::invalid(m, Some("key")))?;
    state.keys.set(&key).map_err(|e| AppError::Internal {
        message: format!("Couldn't save the key in {}: {e}", keys::STORE_NAME),
    })?;
    Ok(state.key_status())
}

#[tauri::command]
pub fn has_api_key(state: State<'_, AppState>) -> KeyStatus {
    state.key_status()
}

#[tauri::command]
pub fn delete_api_key(state: State<'_, AppState>) -> AppResult<KeyStatus> {
    state.keys.delete().map_err(|e| AppError::Internal {
        message: format!("Couldn't remove the key from {}: {e}", keys::STORE_NAME),
    })?;
    Ok(state.key_status())
}

/// What OpenRouter said about the key.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "snake_case", tag = "outcome")]
pub enum KeyTest {
    Accepted,
    Rejected,
    Unreachable { message: String },
    NoKey,
}

/// Send one small request to OpenRouter's key endpoint. Runs only when the
/// user presses Test in Settings.
#[tauri::command]
pub async fn test_api_key(state: State<'_, AppState>) -> AppResult<KeyTest> {
    let Some(key) = state.resolved_key().key else {
        return Ok(KeyTest::NoKey);
    };
    let client = reqwest::Client::builder()
        .timeout(Duration::from_secs(15))
        .build()
        .map_err(|e| AppError::internal(e.to_string()))?;
    let response = client
        .get("https://openrouter.ai/api/v1/key")
        .bearer_auth(key)
        .send()
        .await;
    Ok(match response {
        Ok(r) if r.status().is_success() => KeyTest::Accepted,
        Ok(r) if r.status().as_u16() == 401 || r.status().as_u16() == 403 => KeyTest::Rejected,
        Ok(r) => KeyTest::Unreachable {
            message: format!("OpenRouter answered {}", r.status()),
        },
        Err(e) => KeyTest::Unreachable {
            message: e.to_string(),
        },
    })
}

// ---------------------------------------------------------------------------
// Settings and quitting
// ---------------------------------------------------------------------------

/// Settings plus the defaults the form shows as placeholders.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SettingsView {
    pub settings: Settings,
    pub default_models: DefaultModelsView,
    pub default_projects_dir: String,
    pub projects_root: String,
}

/// Serializable copy of [`DefaultModels`].
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DefaultModelsView {
    pub writer: Option<String>,
    pub editor: Option<String>,
    pub judge: Option<String>,
}

fn view(settings: Settings) -> SettingsView {
    let defaults = engine::default_models();
    SettingsView {
        projects_root: settings.projects_root().display().to_string(),
        settings,
        default_models: DefaultModelsView {
            writer: defaults.writer,
            editor: defaults.editor,
            judge: defaults.judge,
        },
        default_projects_dir: settings::default_projects_dir().display().to_string(),
    }
}

#[tauri::command]
pub fn get_settings(state: State<'_, AppState>) -> SettingsView {
    view(state.settings())
}

#[tauri::command]
pub fn save_settings(state: State<'_, AppState>, settings: Settings) -> AppResult<SettingsView> {
    let settings = settings.normalized()?;
    settings::save(&state.settings_path, &settings)?;
    if let Ok(mut current) = state.settings.lock() {
        *current = settings.clone();
    }
    Ok(view(settings))
}

/// The user confirmed closing while a job runs: cancel it, then quit. The
/// pipeline records the project as cancelled and keeps its files.
#[tauri::command]
pub async fn confirm_quit(app: AppHandle, state: State<'_, AppState>) -> AppResult<()> {
    state.jobs.cancel(None);
    for _ in 0..40 {
        if state.jobs.active().is_none() {
            break;
        }
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
    app.exit(0);
    Ok(())
}

#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]
mod tests {
    use super::*;

    #[test]
    fn styles_list_all_five_bundled_profiles() {
        let names: Vec<String> = list_styles().into_iter().map(|s| s.name).collect();
        for name in [
            "academic",
            "magazine",
            "personal-essay",
            "policy-brief",
            "technical",
        ] {
            assert!(names.iter().any(|n| n == name), "{name} missing: {names:?}");
        }
    }

    #[test]
    fn plan_models_fall_back_to_settings_then_providers_yaml() {
        let defaults = DefaultModels {
            writer: Some("d/w".into()),
            editor: Some("d/e".into()),
            judge: Some("d/j".into()),
        };
        let settings = Settings {
            writer_model: Some("s/w".into()),
            ..Settings::default()
        };
        assert_eq!(
            configured_model("drafting", &settings, &defaults).as_deref(),
            Some("s/w")
        );
        assert_eq!(
            configured_model("evaluation", &settings, &defaults).as_deref(),
            Some("d/e")
        );
        assert_eq!(
            configured_model("judge", &settings, &defaults).as_deref(),
            Some("d/j")
        );
    }

    #[test]
    fn outcomes() {
        assert_eq!(outcome::<()>(&Ok(())), "finished");
        assert_eq!(outcome::<()>(&Err(AppError::Cancelled)), "cancelled");
        assert_eq!(outcome::<()>(&Err(AppError::internal("x"))), "failed");
    }
}
