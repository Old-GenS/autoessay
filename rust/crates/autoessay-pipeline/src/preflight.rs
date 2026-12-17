//! The pre-run check and the dry-run plan.
//!
//! [`preflight`] looks at everything that can make a run fail before its first
//! model call (no key, unknown style, out-of-range settings, the anti-self-
//! review rule, an occupied project folder) and returns every problem at once.
//! It creates nothing on disk. [`plan_run`] is the same information the CLI's
//! `--dry-run` prints, as data.

use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use crate::events::Stage;
use crate::llm::LlmClient;
use crate::orchestrator::PipelineConfig;
use crate::phases::ReviseConfig;
use crate::styles::load_profile;

/// The shortest essay the app will start (a run needs room for a few sections).
pub const MIN_WORDS: u32 = 300;
/// The longest essay the app will start.
pub const MAX_WORDS: u32 = 20_000;
/// The most revision cycles per section the app allows.
pub const MAX_CYCLES: u32 = 10;

/// What a user asks for when they start an essay. Mirrors `autoessay run`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct RunInput {
    /// The seed topic (1 sentence to 1 paragraph).
    pub seed: String,
    /// Optional notes, angles or materials.
    #[serde(default)]
    pub notes: Option<String>,
    /// Style profile name.
    pub profile: String,
    /// Audience level 1 (general) to 5 (expert).
    pub audience: u8,
    /// Target length in words.
    pub target_words: u32,
    /// Maximum revision cycles per section.
    #[serde(default = "default_max_cycles")]
    pub max_cycles: u32,
    /// Check sources against Crossref.
    #[serde(default = "default_true")]
    pub verify_sources: bool,
    /// Review the outline and regenerate it once when weak.
    #[serde(default = "default_true")]
    pub outline_review: bool,
    /// Score with a second judge model too.
    #[serde(default)]
    pub double_judge: bool,
}

fn default_max_cycles() -> u32 {
    3
}

fn default_true() -> bool {
    true
}

impl RunInput {
    /// The pipeline configuration for this input.
    pub fn to_config(&self, project_dir: PathBuf, verbose: bool) -> PipelineConfig {
        PipelineConfig {
            seed: self.seed.trim().to_string(),
            notes: self
                .notes
                .as_ref()
                .map(|n| n.trim().to_string())
                .filter(|n| !n.is_empty()),
            profile_name: self.profile.clone(),
            audience_level: self.audience,
            target_words: self.target_words,
            project_dir,
            verbose,
            verify_sources: self.verify_sources,
            review_outline: self.outline_review,
            double_judge: self.double_judge,
            crossref_email: None,
            revise: ReviseConfig {
                max_cycles: self.max_cycles,
                ..ReviseConfig::default()
            },
        }
    }
}

/// Why a run cannot start yet.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ProblemCode {
    /// No API key in any source.
    MissingKey,
    /// The seed is empty.
    EmptySeed,
    /// The style profile does not exist.
    ProfileNotFound,
    /// Audience is outside 1 to 5.
    AudienceOutOfRange,
    /// Target words outside MIN_WORDS..=MAX_WORDS.
    WordsOutOfRange,
    /// Max cycles outside 1..=MAX_CYCLES.
    CyclesOutOfRange,
    /// Drafting and evaluation use the same model.
    SameModel,
    /// Second judge is on but no judge model is configured.
    JudgeMissing,
    /// The judge model equals the writer or editor.
    JudgeSameModel,
    /// The project folder exists and has files in it.
    FolderNotEmpty,
    /// The project folder cannot be written.
    FolderNotWritable,
}

/// One reason a run cannot start, with the form field it belongs to.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Problem {
    /// What is wrong.
    pub code: ProblemCode,
    /// The input field to show it next to (`seed`, `profile`, ... or `key`,
    /// `models`, `folder`).
    pub field: String,
    /// A sentence for the user.
    pub message: String,
}

impl Problem {
    fn new(code: ProblemCode, field: &str, message: impl Into<String>) -> Self {
        Problem {
            code,
            field: field.to_string(),
            message: message.into(),
        }
    }
}

/// Check everything that can stop a run before its first model call.
///
/// Returns every problem found, or an empty list when the run can start.
/// Writes nothing to disk.
pub fn preflight<C: LlmClient>(
    llm: &C,
    input: &RunInput,
    project_dir: &Path,
    styles_dir: Option<&Path>,
) -> Vec<Problem> {
    let mut problems = Vec::new();

    if let Some(missing) = llm.missing_credentials() {
        problems.push(Problem::new(
            ProblemCode::MissingKey,
            "key",
            format!("No OpenRouter key is saved yet: {missing}."),
        ));
    }
    if input.seed.trim().is_empty() {
        problems.push(Problem::new(
            ProblemCode::EmptySeed,
            "seed",
            "Write a topic for the essay.",
        ));
    }
    if load_profile(&input.profile, styles_dir).is_err() {
        problems.push(Problem::new(
            ProblemCode::ProfileNotFound,
            "profile",
            format!("There is no style called \"{}\".", input.profile),
        ));
    }
    if !(1..=5).contains(&input.audience) {
        problems.push(Problem::new(
            ProblemCode::AudienceOutOfRange,
            "audience",
            "Audience must be between 1 (general) and 5 (expert).",
        ));
    }
    if !(MIN_WORDS..=MAX_WORDS).contains(&input.target_words) {
        problems.push(Problem::new(
            ProblemCode::WordsOutOfRange,
            "target_words",
            format!("Target length must be between {MIN_WORDS} and {MAX_WORDS} words."),
        ));
    }
    if !(1..=MAX_CYCLES).contains(&input.max_cycles) {
        problems.push(Problem::new(
            ProblemCode::CyclesOutOfRange,
            "max_cycles",
            format!("Revision cycles must be between 1 and {MAX_CYCLES}."),
        ));
    }

    model_problems(llm, input.double_judge, &mut problems);
    folder_problems(project_dir, &mut problems);
    problems
}

fn model_problems<C: LlmClient>(llm: &C, double_judge: bool, problems: &mut Vec<Problem>) {
    let drafting = llm.route_for_role("drafting");
    let evaluation = llm.route_for_role("evaluation");
    if let (Some(d), Some(e)) = (&drafting, &evaluation) {
        if d == e {
            problems.push(Problem::new(
                ProblemCode::SameModel,
                "models",
                format!(
                    "The writer and the editor are both {}. Pick a different editor model so drafts are never graded by the model that wrote them.",
                    d.model
                ),
            ));
        }
    }
    if double_judge && (drafting.is_some() || evaluation.is_some()) {
        match llm.route_for_role("judge") {
            None => problems.push(Problem::new(
                ProblemCode::JudgeMissing,
                "models",
                "Second judge is on, but no judge model is set.",
            )),
            Some(judge) => {
                let clash = [&drafting, &evaluation]
                    .into_iter()
                    .flatten()
                    .any(|route| route == &judge);
                if clash {
                    problems.push(Problem::new(
                        ProblemCode::JudgeSameModel,
                        "models",
                        format!(
                            "The judge model {} must differ from the writer and the editor.",
                            judge.model
                        ),
                    ));
                }
            }
        }
    }
}

fn folder_problems(project_dir: &Path, problems: &mut Vec<Problem>) {
    if project_dir.exists() {
        let has_files = std::fs::read_dir(project_dir)
            .map(|mut entries| entries.next().is_some())
            .unwrap_or(true);
        if has_files {
            problems.push(Problem::new(
                ProblemCode::FolderNotEmpty,
                "folder",
                format!(
                    "{} already has files in it. Choose another name.",
                    project_dir.display()
                ),
            ));
            return;
        }
    }
    if let Some(ancestor) = nearest_existing_ancestor(project_dir) {
        let read_only = std::fs::metadata(&ancestor)
            .map(|m| !m.is_dir() || m.permissions().readonly())
            .unwrap_or(true);
        if read_only {
            problems.push(Problem::new(
                ProblemCode::FolderNotWritable,
                "folder",
                format!("{} cannot be written to.", ancestor.display()),
            ));
        }
    }
}

fn nearest_existing_ancestor(path: &Path) -> Option<PathBuf> {
    let mut current = Some(path);
    while let Some(p) = current {
        if p.exists() {
            return Some(p.to_path_buf());
        }
        current = p.parent();
    }
    None
}

/// A folder name from the seed: lower case, ASCII letters and digits, the
/// first six words joined by dashes. Matches what the CLI has always used.
pub fn project_slug(seed: &str) -> String {
    let slug: String = seed
        .to_lowercase()
        .chars()
        .map(|c| if c.is_ascii_alphanumeric() { c } else { '-' })
        .collect::<String>()
        .split('-')
        .filter(|s| !s.is_empty())
        .take(6)
        .collect::<Vec<_>>()
        .join("-");
    if slug.is_empty() {
        "project".to_string()
    } else {
        slug
    }
}

/// The first free folder for a seed under `root`: `slug`, then `slug-2`,
/// `slug-3` and so on. A folder that exists but is empty counts as free.
pub fn unique_project_dir(root: &Path, seed: &str) -> PathBuf {
    let slug = project_slug(seed);
    for n in 1..10_000u32 {
        let name = if n == 1 {
            slug.clone()
        } else {
            format!("{slug}-{n}")
        };
        let candidate = root.join(name);
        let free = match std::fs::read_dir(&candidate) {
            Ok(mut entries) => entries.next().is_none(),
            Err(_) => !candidate.exists(),
        };
        if free {
            return candidate;
        }
    }
    root.join(format!("{slug}-{}", crate::orchestrator::unix_now()))
}

/// The role-to-model routing a run will use.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ModelRoute {
    /// Pipeline role, e.g. "drafting".
    pub role: String,
    /// The model it resolves to, when a key is available.
    pub model: Option<String>,
}

/// What a run would do, without calling any model (`--dry-run`).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct RunPlan {
    pub seed: String,
    pub profile: String,
    pub profile_use_case: String,
    pub audience: u8,
    pub target_words: u32,
    pub project_dir: String,
    pub max_cycles: u32,
    pub verify_sources: bool,
    pub outline_review: bool,
    pub double_judge: bool,
    /// The stages that will run, in order.
    pub stages: Vec<Stage>,
    /// Which model each role resolves to.
    pub models: Vec<ModelRoute>,
    /// Upper bound on model calls per section: one draft plus, per cycle, an
    /// evaluation, a brief and a rewrite, plus the final evaluation.
    pub max_calls_per_section: u32,
}

/// Build the dry-run plan for an input. Makes no model calls.
pub fn plan_run<C: LlmClient>(
    llm: &C,
    input: &RunInput,
    project_dir: &Path,
    styles_dir: Option<&Path>,
) -> RunPlan {
    let use_case = load_profile(&input.profile, styles_dir)
        .map(|p| p.use_case)
        .unwrap_or_default();
    let mut stages = vec![Stage::Research];
    if input.verify_sources {
        stages.push(Stage::VerifySources);
    }
    stages.push(Stage::Outline);
    if input.outline_review {
        stages.push(Stage::OutlineReview);
    }
    stages.push(Stage::Sections);
    stages.push(Stage::Assemble);

    let mut roles = vec!["research", "drafting", "evaluation", "revision"];
    if input.double_judge {
        roles.push("judge");
    }
    let models = roles
        .into_iter()
        .map(|role| ModelRoute {
            role: role.to_string(),
            model: llm.route_for_role(role).map(|r| r.model),
        })
        .collect();
    let judges = if input.double_judge { 2 } else { 1 };

    RunPlan {
        seed: input.seed.trim().to_string(),
        profile: input.profile.clone(),
        profile_use_case: use_case,
        audience: input.audience,
        target_words: input.target_words,
        project_dir: project_dir.display().to_string(),
        max_cycles: input.max_cycles,
        verify_sources: input.verify_sources,
        outline_review: input.outline_review,
        double_judge: input.double_judge,
        stages,
        models,
        max_calls_per_section: 1 + input.max_cycles * (judges + 2) + judges,
    }
}
