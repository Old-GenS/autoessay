//! Reading and editing project folders.
//!
//! A project is the folder a run writes (see orchestrator.rs for the layout).
//! This module lists projects, loads everything in one, reads archived
//! revisions, saves hand edits (archiving the old text and reassembling
//! essay.md) and records new scores. The desktop app is built on it; nothing
//! here calls a model.

use std::path::{Path, PathBuf};

use autoessay_core::{
    EvaluationResult, OutlineReview, Phase, ProjectState, RunStatus, SectionState, SectionStatus,
    SourcesFile, StyleMetrics, StyleProfile,
};
use serde::{Deserialize, Serialize};

use crate::error::{PipelineError, PipelineResult};
use crate::orchestrator::{scores_of, write_state};
use crate::styles::load_profile;

/// One row of the project list.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ProjectSummary {
    /// Absolute path of the project folder.
    pub dir: String,
    /// The folder's name.
    pub name: String,
    /// Display title (from state.json, else seed.md, else the folder name).
    pub title: String,
    /// Style profile name.
    pub style: String,
    /// `running`, `complete`, `cancelled`, `failed` or `incomplete`.
    pub status: String,
    /// The stage that failed, when status is `failed`.
    pub failed_stage: Option<String>,
    pub overall_score: Option<f64>,
    pub word_count: Option<u32>,
    pub target_words: u32,
    /// Number of sections in the outline.
    pub sections: u32,
    /// Last change, seconds since the Unix epoch.
    pub updated_unix: Option<u64>,
}

/// One section with its text, state and archived versions.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct SectionDetail {
    pub id: String,
    pub title: String,
    /// The section's current text, without its heading line.
    pub text: String,
    /// The section's entry in state.json, when there is one.
    pub state: Option<SectionState>,
    /// Archived version numbers (revisions/<id>-v<N>.md), ascending.
    pub versions: Vec<u32>,
}

/// Everything in a project folder.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ProjectDetail {
    pub summary: ProjectSummary,
    pub seed_md: Option<String>,
    pub research_md: Option<String>,
    pub outline_md: Option<String>,
    pub outline_review: Option<OutlineReview>,
    pub sources: SourcesFile,
    pub state: Option<ProjectState>,
    pub sections: Vec<SectionDetail>,
    pub essay_md: Option<String>,
    pub essay_metrics: Option<StyleMetrics>,
    pub panel_md: Option<String>,
    pub improvements_md: Option<String>,
}

/// True when a folder looks like a project (has state.json or seed.md).
pub fn is_project_dir(dir: &Path) -> bool {
    dir.join("state.json").is_file() || dir.join("seed.md").is_file()
}

/// Every project directly under `root`, most recently changed first.
/// A missing root gives an empty list.
pub fn list_projects(root: &Path) -> Vec<ProjectSummary> {
    let entries = match std::fs::read_dir(root) {
        Ok(entries) => entries,
        Err(_) => return Vec::new(),
    };
    let mut out: Vec<ProjectSummary> = entries
        .flatten()
        .map(|entry| entry.path())
        .filter(|path| path.is_dir() && is_project_dir(path))
        .map(|path| summarize(&path))
        .collect();
    out.sort_by(|a, b| {
        b.updated_unix
            .unwrap_or(0)
            .cmp(&a.updated_unix.unwrap_or(0))
            .then_with(|| a.name.cmp(&b.name))
    });
    out
}

/// Read state.json, if present and valid.
pub fn read_state(dir: &Path) -> Option<ProjectState> {
    let json = std::fs::read_to_string(dir.join("state.json")).ok()?;
    ProjectState::from_json(&json).ok()
}

/// The list row for one project folder.
pub fn summarize(dir: &Path) -> ProjectSummary {
    let state = read_state(dir);
    let name = dir
        .file_name()
        .map(|n| n.to_string_lossy().to_string())
        .unwrap_or_default();
    let title = state
        .as_ref()
        .and_then(|s| s.title.clone())
        .or_else(|| seed_topic(dir))
        .unwrap_or_else(|| name.clone());
    let status = match &state {
        Some(s) => status_label(s),
        None => "incomplete".to_string(),
    };
    let updated_unix = state
        .as_ref()
        .and_then(|s| s.updated_unix)
        .or_else(|| modified_unix(&dir.join("state.json")))
        .or_else(|| modified_unix(dir));
    ProjectSummary {
        dir: dir.display().to_string(),
        name,
        title,
        style: state
            .as_ref()
            .map(|s| s.style_profile.clone())
            .unwrap_or_default(),
        status,
        failed_stage: state.as_ref().and_then(|s| s.failed_stage.clone()),
        overall_score: state.as_ref().and_then(|s| s.overall_score),
        word_count: state.as_ref().and_then(|s| s.word_count),
        target_words: state.as_ref().map(|s| s.target_words).unwrap_or(0),
        sections: state.as_ref().map(|s| s.sections.len() as u32).unwrap_or(0),
        updated_unix,
    }
}

/// `running`, `complete`, `cancelled`, `failed`, or `incomplete` for older
/// state files that stopped before the end.
pub fn status_label(state: &ProjectState) -> String {
    match state.status {
        Some(RunStatus::Running) => "running",
        Some(RunStatus::Complete) => "complete",
        Some(RunStatus::Cancelled) => "cancelled",
        Some(RunStatus::Failed) => "failed",
        None if state.phase == Phase::Complete => "complete",
        None => "incomplete",
    }
    .to_string()
}

fn modified_unix(path: &Path) -> Option<u64> {
    let modified = std::fs::metadata(path).ok()?.modified().ok()?;
    modified
        .duration_since(std::time::UNIX_EPOCH)
        .ok()
        .map(|d| d.as_secs())
}

/// The topic line from an older seed.md (`**Topic:** ...`).
fn seed_topic(dir: &Path) -> Option<String> {
    let text = std::fs::read_to_string(dir.join("seed.md")).ok()?;
    text.lines()
        .find_map(|line| line.strip_prefix("**Topic:**"))
        .map(|topic| crate::orchestrator::title_from_seed(topic.trim()))
}

fn read_optional(path: &Path) -> Option<String> {
    std::fs::read_to_string(path).ok()
}

/// Load everything in a project folder.
pub fn load_project(dir: &Path) -> PipelineResult<ProjectDetail> {
    if !is_project_dir(dir) {
        return Err(PipelineError::project(format!(
            "{} is not an autoessay project",
            dir.display()
        )));
    }
    let state = read_state(dir);
    let sources = read_optional(&dir.join("sources.json"))
        .and_then(|json| SourcesFile::from_json(&json).ok())
        .unwrap_or_default();
    let outline_review = read_optional(&dir.join("outline-review.json"))
        .and_then(|json| serde_json::from_str(&json).ok());
    let essay_md = read_optional(&dir.join("essay.md"));
    let essay_metrics = essay_md.as_deref().map(StyleMetrics::measure);

    Ok(ProjectDetail {
        summary: summarize(dir),
        seed_md: read_optional(&dir.join("seed.md")),
        research_md: read_optional(&dir.join("research.md")),
        outline_md: read_optional(&dir.join("outline.md")),
        outline_review,
        sources,
        sections: load_sections(dir, state.as_ref()),
        state,
        essay_md,
        essay_metrics,
        panel_md: read_optional(&dir.join("panel.md")),
        improvements_md: read_optional(&dir.join("improvements.md")),
    })
}

/// Sections in document order: from state.json when present, else from the
/// files in sections/.
fn load_sections(dir: &Path, state: Option<&ProjectState>) -> Vec<SectionDetail> {
    let mut ids: Vec<String> = state
        .map(|s| s.sections.iter().map(|sec| sec.id.clone()).collect())
        .unwrap_or_default();
    if ids.is_empty() {
        if let Ok(entries) = std::fs::read_dir(dir.join("sections")) {
            ids = entries
                .flatten()
                .filter_map(|e| {
                    let name = e.file_name().to_string_lossy().to_string();
                    name.strip_suffix(".md").map(str::to_string)
                })
                .filter(|id| valid_section_id(id))
                .collect();
            ids.sort();
        }
    }
    ids.into_iter()
        .map(|id| {
            let body = read_optional(&section_path(dir, &id)).unwrap_or_default();
            let entry = state.and_then(|s| s.section(&id)).cloned();
            let title = entry
                .as_ref()
                .map(|e| e.title.clone())
                .or_else(|| leading_heading(&body))
                .unwrap_or_else(|| id.clone());
            SectionDetail {
                versions: list_versions(dir, &id),
                text: strip_leading_heading(&body),
                title,
                state: entry,
                id,
            }
        })
        .collect()
}

/// Section ids look like `sec_01`. Anything else is refused, so an id can
/// never point outside the project folder.
pub fn valid_section_id(id: &str) -> bool {
    id.strip_prefix("sec_")
        .is_some_and(|n| !n.is_empty() && n.chars().all(|c| c.is_ascii_digit()))
}

fn check_section_id(id: &str) -> PipelineResult<()> {
    if valid_section_id(id) {
        Ok(())
    } else {
        Err(PipelineError::invalid_input(format!(
            "not a section id: {id}"
        )))
    }
}

fn section_path(dir: &Path, id: &str) -> PathBuf {
    dir.join("sections").join(format!("{id}.md"))
}

fn version_path(dir: &Path, id: &str, version: u32) -> PathBuf {
    dir.join("revisions").join(format!("{id}-v{version}.md"))
}

/// Archived version numbers for a section, ascending.
pub fn list_versions(dir: &Path, id: &str) -> Vec<u32> {
    let prefix = format!("{id}-v");
    let mut out: Vec<u32> = std::fs::read_dir(dir.join("revisions"))
        .map(|entries| {
            entries
                .flatten()
                .filter_map(|e| {
                    let name = e.file_name().to_string_lossy().to_string();
                    name.strip_prefix(&prefix)?
                        .strip_suffix(".md")?
                        .parse::<u32>()
                        .ok()
                })
                .collect()
        })
        .unwrap_or_default();
    out.sort_unstable();
    out
}

/// One archived version's text, without its heading line.
pub fn read_revision(dir: &Path, id: &str, version: u32) -> PipelineResult<String> {
    check_section_id(id)?;
    let path = version_path(dir, id, version);
    let body = std::fs::read_to_string(&path)
        .map_err(|e| PipelineError::project(format!("failed to read {}: {e}", path.display())))?;
    Ok(strip_leading_heading(&body))
}

/// Copy a section's current file to the next free version number and return
/// that number. When the section has never been archived, the current text
/// becomes v1.
pub fn archive_current(dir: &Path, id: &str) -> PipelineResult<u32> {
    check_section_id(id)?;
    let current = std::fs::read_to_string(section_path(dir, id))?;
    let versions = list_versions(dir, id);
    // Skip archiving when the newest archive already holds this exact text.
    if let Some(&last) = versions.last() {
        if std::fs::read_to_string(version_path(dir, id, last)).ok() == Some(current.clone()) {
            return Ok(last);
        }
    }
    let next = versions.last().map_or(1, |v| v + 1);
    std::fs::create_dir_all(dir.join("revisions"))?;
    std::fs::write(version_path(dir, id, next), current)?;
    Ok(next)
}

/// Save a hand edit to a section.
///
/// The old text is archived first, the new text is written with the section's
/// heading, the section is marked "edited, not scored" in state.json, and
/// essay.md is reassembled. Returns the section's new state.
pub fn save_section(dir: &Path, id: &str, text: &str) -> PipelineResult<SectionState> {
    check_section_id(id)?;
    if !section_path(dir, id).is_file() {
        return Err(PipelineError::project(format!(
            "no section {id} in this project"
        )));
    }
    archive_current(dir, id)?;
    let mut state = read_state(dir).unwrap_or_default();
    let title = state
        .section(id)
        .map(|s| s.title.clone())
        .or_else(|| {
            std::fs::read_to_string(section_path(dir, id))
                .ok()
                .and_then(|b| leading_heading(&b))
        })
        .unwrap_or_else(|| id.to_string());
    let body = format!("## {title}\n\n{}\n", text.trim());
    std::fs::write(section_path(dir, id), &body)?;
    // Archive the edit too, so the timeline shows it as its own version.
    archive_current(dir, id)?;

    let metrics = StyleMetrics::measure(text);
    let entry = match state.section_mut(id) {
        Some(entry) => entry,
        None => {
            state.sections.push(SectionState {
                id: id.to_string(),
                title: title.clone(),
                ..SectionState::default()
            });
            state
                .sections
                .last_mut()
                .ok_or_else(|| PipelineError::project("section list is empty"))?
        }
    };
    entry.edited = true;
    entry.status = SectionStatus::Drafted;
    entry.style_metrics = Some(metrics);
    let updated = entry.clone();
    reassemble(dir, &mut state)?;
    Ok(updated)
}

/// Record a new evaluation for a section's current text and refresh the
/// overall score. Clears the "edited, not scored" mark.
pub fn record_evaluation(
    dir: &Path,
    id: &str,
    evaluation: &EvaluationResult,
) -> PipelineResult<SectionState> {
    check_section_id(id)?;
    let mut state =
        read_state(dir).ok_or_else(|| PipelineError::project("this project has no state.json"))?;
    let text = std::fs::read_to_string(section_path(dir, id))
        .map(|b| strip_leading_heading(&b))
        .unwrap_or_default();
    let entry = state
        .section_mut(id)
        .ok_or_else(|| PipelineError::project(format!("no section {id} in state.json")))?;
    entry.scores = scores_of(evaluation);
    entry.hallucination_flags = evaluation.hallucination_flags.clone();
    entry.claims = evaluation.claims.clone();
    entry.last_notes = evaluation.notes.clone();
    entry.edited = false;
    entry.style_metrics = Some(StyleMetrics::measure(&text));
    entry.status = if evaluation.passed() {
        SectionStatus::Complete
    } else {
        SectionStatus::Drafted
    };
    let updated = entry.clone();
    refresh_overall(&mut state);
    write_state(&mut state, dir)?;
    Ok(updated)
}

/// Mean of the scored sections' means (sections never scored are skipped).
fn refresh_overall(state: &mut ProjectState) {
    let means: Vec<f64> = state
        .sections
        .iter()
        .filter(|s| s.scores != autoessay_core::Scores::default())
        .map(|s| {
            (s.scores.accuracy + s.scores.coherence + s.scores.style + s.scores.source_integrity)
                / 4.0
        })
        .collect();
    if !means.is_empty() {
        state.overall_score = Some(means.iter().sum::<f64>() / means.len() as f64);
    }
}

/// Rebuild essay.md from the section files, keeping its title line, and
/// update the word count in state.json.
pub fn reassemble(dir: &Path, state: &mut ProjectState) -> PipelineResult<String> {
    let title_line = read_optional(&dir.join("essay.md"))
        .and_then(|essay| {
            essay
                .lines()
                .next()
                .filter(|l| l.starts_with("# "))
                .map(str::to_string)
        })
        .or_else(|| state.seed.as_ref().map(|s| format!("# {}", s.trim())))
        .unwrap_or_else(|| "# Essay".to_string());

    let mut out = format!("{title_line}\n\n");
    for section in load_sections(dir, Some(state)) {
        let body = read_optional(&section_path(dir, &section.id)).unwrap_or_default();
        if body.trim().is_empty() {
            continue;
        }
        out.push_str(body.trim_end());
        out.push_str("\n\n");
    }
    let essay = out.trim_end().to_string() + "\n";
    std::fs::write(dir.join("essay.md"), &essay)?;
    state.word_count = Some(StyleMetrics::measure(&essay).words);
    refresh_overall(state);
    write_state(state, dir)?;
    Ok(essay)
}

/// Body text without a leading `#` heading line.
pub fn strip_leading_heading(body: &str) -> String {
    let mut lines = body.lines();
    if let Some(first) = lines.next() {
        if first.trim_start().starts_with('#') {
            return lines.collect::<Vec<_>>().join("\n").trim().to_string();
        }
    }
    body.trim().to_string()
}

/// The text of the first heading line, if the document starts with one.
pub fn leading_heading(body: &str) -> Option<String> {
    let first = body.lines().next()?;
    let trimmed = first.trim_start();
    if !trimmed.starts_with('#') {
        return None;
    }
    let title = trimmed.trim_start_matches('#').trim();
    if title.is_empty() {
        None
    } else {
        Some(title.to_string())
    }
}

/// Build the context passed to the prompt-improvement phase (`improve`).
pub fn project_context(project_dir: &Path) -> PipelineResult<String> {
    let state_path = project_dir.join("state.json");
    let essay = read_project_essay(project_dir)?;
    let mut out = String::from("# Project context\n\n");
    if state_path.exists() {
        let state = std::fs::read_to_string(&state_path)?;
        out.push_str("## state.json (scores, flags, claims, evaluation notes)\n\n```json\n");
        out.push_str(&truncate_text(&state, 16_000));
        out.push_str("\n```\n\n");
    }
    out.push_str("## essay.md\n\n");
    out.push_str(&truncate_text(&essay, 24_000));
    out.push('\n');
    Ok(out)
}
/// Read essay.md, falling back to concatenated sections for older projects.
pub fn read_project_essay(project_dir: &Path) -> PipelineResult<String> {
    let essay_path = project_dir.join("essay.md");
    if essay_path.exists() {
        return Ok(std::fs::read_to_string(&essay_path)?);
    }
    let sections_dir = project_dir.join("sections");
    let mut paths: Vec<PathBuf> = match std::fs::read_dir(&sections_dir) {
        Ok(entries) => entries
            .flatten()
            .map(|entry| entry.path())
            .filter(|path| path.extension().is_some_and(|ext| ext == "md"))
            .collect(),
        Err(_) => Vec::new(),
    };
    paths.sort();
    let mut out = String::new();
    for path in paths {
        out.push_str(&std::fs::read_to_string(&path)?);
        out.push_str("\n\n");
    }
    if out.trim().is_empty() {
        return Err(PipelineError::project(format!(
            "no essay.md or sections/*.md found in {}",
            project_dir.display()
        )));
    }
    Ok(out)
}
pub fn truncate_text(text: &str, max: usize) -> String {
    if text.len() <= max {
        return text.to_string();
    }
    let mut end = max;
    while end > 0 && !text.is_char_boundary(end) {
        end -= 1;
    }
    format!("{}…", &text[..end])
}
/// Resolve a style profile, preferring the explicit flag, then state.json.
pub fn resolve_style(explicit: Option<&str>, project_dir: &Path) -> PipelineResult<StyleProfile> {
    if let Some(name) = explicit {
        return load_profile(name, None);
    }
    let state_path = project_dir.join("state.json");
    if let Ok(json) = std::fs::read_to_string(&state_path) {
        if let Ok(state) = ProjectState::from_json(&json) {
            return load_profile(&state.style_profile, None);
        }
    }
    load_profile("magazine", None)
}
