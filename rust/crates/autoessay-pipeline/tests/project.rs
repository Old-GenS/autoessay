// Tests are the one place where unwrap/expect/panic! are allowed.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

//! The pre-run check, project folders (list, load, edit, re-score) and export.

use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::Duration;

use autoessay_core::{EvaluationResult, ProjectState};
use autoessay_pipeline::demo::DemoLlm;
use autoessay_pipeline::events::RunContext;
use autoessay_pipeline::export::{essay_html, export_essay, ExportFormat};
use autoessay_pipeline::llm::{LlmClient, MockLlm, Route};
use autoessay_pipeline::orchestrator::run_pipeline_with;
use autoessay_pipeline::preflight::{
    plan_run, preflight, project_slug, unique_project_dir, ProblemCode, RunInput,
};
use autoessay_pipeline::project::{
    list_projects, list_versions, load_project, read_revision, record_evaluation, save_section,
    valid_section_id,
};
use autoessay_pipeline::styles::load_profile;
use autoessay_pipeline::{ChatRequest, LlmResponse, PipelineError, PipelineResult};

static COUNTER: AtomicU64 = AtomicU64::new(0);

fn temp_dir() -> PathBuf {
    let n = COUNTER.fetch_add(1, Ordering::SeqCst);
    let dir =
        std::env::temp_dir().join(format!("autoessay-project-test-{}-{n}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

fn input() -> RunInput {
    RunInput {
        seed: "Why walking matters".into(),
        notes: None,
        profile: "magazine".into(),
        audience: 3,
        target_words: 1200,
        max_cycles: 3,
        verify_sources: false,
        outline_review: true,
        double_judge: false,
    }
}

/// Routes every role to models chosen by the test, with or without a key.
struct RoutedLlm {
    writer: &'static str,
    editor: &'static str,
    judge: Option<&'static str>,
    key: bool,
}

impl LlmClient for RoutedLlm {
    async fn chat(&self, _request: ChatRequest) -> PipelineResult<LlmResponse> {
        Err(PipelineError::Llm("not in this test".into()))
    }
    fn route_for_role(&self, role: &str) -> Option<Route> {
        let model = match role {
            "drafting" | "revision" => self.writer,
            "judge" => self.judge?,
            _ => self.editor,
        };
        Some(Route {
            provider: "openrouter".into(),
            model: model.into(),
        })
    }
    fn missing_credentials(&self) -> Option<String> {
        (!self.key).then(|| "set OPENROUTER_API_KEY".to_string())
    }
}

fn codes(problems: &[autoessay_pipeline::preflight::Problem]) -> Vec<ProblemCode> {
    problems.iter().map(|p| p.code).collect()
}

#[test]
fn preflight_passes_a_good_input_and_writes_nothing() {
    let root = temp_dir();
    let dir = root.join("new-essay");
    let problems = preflight(&MockLlm::always(""), &input(), &dir, None);
    assert!(problems.is_empty(), "{problems:?}");
    assert!(!dir.exists(), "preflight creates nothing");
}

#[test]
fn preflight_reports_every_problem_at_once() {
    let root = temp_dir();
    std::fs::write(root.join("taken.txt"), "x").unwrap();
    let llm = RoutedLlm {
        writer: "same/model",
        editor: "same/model",
        judge: None,
        key: false,
    };
    let bad = RunInput {
        seed: "  ".into(),
        profile: "no-such-style".into(),
        audience: 9,
        target_words: 50,
        max_cycles: 0,
        double_judge: true,
        ..input()
    };
    let problems = preflight(&llm, &bad, &root, None);
    let found = codes(&problems);
    for code in [
        ProblemCode::MissingKey,
        ProblemCode::EmptySeed,
        ProblemCode::ProfileNotFound,
        ProblemCode::AudienceOutOfRange,
        ProblemCode::WordsOutOfRange,
        ProblemCode::CyclesOutOfRange,
        ProblemCode::SameModel,
        ProblemCode::JudgeMissing,
        ProblemCode::FolderNotEmpty,
    ] {
        assert!(found.contains(&code), "missing {code:?} in {found:?}");
    }
    let key = problems
        .iter()
        .find(|p| p.code == ProblemCode::MissingKey)
        .unwrap();
    assert_eq!(key.field, "key");
}

#[test]
fn preflight_flags_a_judge_that_matches_the_editor() {
    let llm = RoutedLlm {
        writer: "w",
        editor: "e",
        judge: Some("e"),
        key: true,
    };
    let problems = preflight(
        &llm,
        &RunInput {
            double_judge: true,
            ..input()
        },
        &temp_dir().join("x"),
        None,
    );
    assert_eq!(codes(&problems), vec![ProblemCode::JudgeSameModel]);
}

#[test]
fn plan_lists_stages_and_models() {
    let llm = RoutedLlm {
        writer: "w",
        editor: "e",
        judge: None,
        key: true,
    };
    let plan = plan_run(&llm, &input(), Path::new("/tmp/p"), None);
    assert_eq!(plan.stages.len(), 5, "no verify stage: {:?}", plan.stages);
    assert!(plan.profile_use_case.len() > 3);
    let drafting = plan.models.iter().find(|m| m.role == "drafting").unwrap();
    assert_eq!(drafting.model.as_deref(), Some("w"));
    assert_eq!(plan.max_calls_per_section, 1 + 3 * 3 + 1);
}

#[test]
fn slugs_and_unique_folders() {
    assert_eq!(
        project_slug("Why does the bridge sing? A long question here"),
        "why-does-the-bridge-sing-a"
    );
    assert_eq!(project_slug("!!!"), "project");
    let root = temp_dir();
    let first = unique_project_dir(&root, "Walking");
    assert_eq!(first, root.join("walking"));
    std::fs::create_dir_all(&first).unwrap();
    // An empty folder is still free.
    assert_eq!(unique_project_dir(&root, "Walking"), first);
    std::fs::write(first.join("seed.md"), "x").unwrap();
    assert_eq!(unique_project_dir(&root, "Walking"), root.join("walking-2"));
}

async fn demo_project(root: &Path) -> PathBuf {
    let dir = root.join("walking");
    let style = load_profile("magazine", None).unwrap();
    let config = input().to_config(dir.clone(), false);
    run_pipeline_with(
        &DemoLlm::new(Duration::ZERO),
        &config,
        &style,
        &RunContext::silent(),
    )
    .await
    .unwrap();
    dir
}

#[tokio::test]
async fn list_and_load_a_finished_project() {
    let root = temp_dir();
    let dir = demo_project(&root).await;
    // An unrelated folder is ignored.
    std::fs::create_dir_all(root.join("not-a-project")).unwrap();

    let projects = list_projects(&root);
    assert_eq!(projects.len(), 1);
    let row = &projects[0];
    assert_eq!(row.title, "Why walking matters");
    assert_eq!(row.status, "complete");
    assert_eq!(row.style, "magazine");
    assert_eq!(row.sections, 3);
    assert!(row.overall_score.unwrap() > 8.0);

    let detail = load_project(&dir).unwrap();
    assert_eq!(detail.sections.len(), 3);
    assert_eq!(detail.sections[0].versions, vec![1, 2]);
    assert!(!detail.sections[0].text.starts_with('#'));
    assert_eq!(detail.sources.sources.len(), 2);
    assert!(detail.outline_review.unwrap().passed());
    assert!(detail
        .essay_md
        .unwrap()
        .starts_with("# Why walking matters"));
    assert!(detail.essay_metrics.unwrap().words > 50);

    let v1 = read_revision(&dir, "sec_01", 1).unwrap();
    assert!(v1.contains("doubles lifespan"), "v1 is the first draft");
    assert!(read_revision(&dir, "../state", 1).is_err());
}

#[tokio::test]
async fn editing_a_section_archives_marks_and_reassembles() {
    let root = temp_dir();
    let dir = demo_project(&root).await;

    let updated = save_section(&dir, "sec_02", "A brand new paragraph about pavements.").unwrap();
    assert!(updated.edited);
    assert_eq!(list_versions(&dir, "sec_02"), vec![1, 2, 3]);
    assert_eq!(
        read_revision(&dir, "sec_02", 3).unwrap(),
        "A brand new paragraph about pavements."
    );
    let essay = std::fs::read_to_string(dir.join("essay.md")).unwrap();
    assert!(essay.starts_with("# Why walking matters"));
    assert!(essay.contains("A brand new paragraph about pavements."));
    let section = std::fs::read_to_string(dir.join("sections/sec_02.md")).unwrap();
    assert!(section.starts_with("## Streets Decide"), "heading is kept");

    // Saving the same text again adds no duplicate version.
    save_section(&dir, "sec_02", "A brand new paragraph about pavements.").unwrap();
    assert_eq!(list_versions(&dir, "sec_02"), vec![1, 2, 3]);

    // A new score clears the edited mark.
    let eval = EvaluationResult {
        accuracy: 9.0,
        coherence: 9.0,
        style: 9.0,
        source_integrity: 9.0,
        overall: "pass".into(),
        ..EvaluationResult::default()
    };
    let scored = record_evaluation(&dir, "sec_02", &eval).unwrap();
    assert!(!scored.edited);
    let state: ProjectState =
        ProjectState::from_json(&std::fs::read_to_string(dir.join("state.json")).unwrap()).unwrap();
    assert!(!state.sections[1].edited);

    assert!(save_section(&dir, "../../etc", "x").is_err());
    assert!(save_section(&dir, "sec_99", "x").is_err());
}

#[test]
fn old_projects_without_status_still_list() {
    let root = temp_dir();
    let dir = root.join("old");
    std::fs::create_dir_all(dir.join("sections")).unwrap();
    std::fs::write(
        dir.join("state.json"),
        r#"{"phase": "drafting", "style_profile": "academic", "audience_level": 4, "target_words": 3000,
            "sections": [{"id": "sec_01", "title": "Intro", "status": "drafted"}]}"#,
    )
    .unwrap();
    std::fs::write(dir.join("seed.md"), "# Seed\n\n**Topic:** Tides and time\n").unwrap();
    std::fs::write(dir.join("sections/sec_01.md"), "## Intro\n\nBody.").unwrap();

    let rows = list_projects(&root);
    assert_eq!(rows[0].status, "incomplete");
    assert_eq!(rows[0].title, "Tides and time");
    let detail = load_project(&dir).unwrap();
    assert_eq!(detail.sections[0].text, "Body.");
    assert!(detail.sections[0].versions.is_empty());
}

#[test]
fn section_ids_are_validated() {
    assert!(valid_section_id("sec_01"));
    assert!(valid_section_id("sec_123"));
    assert!(!valid_section_id("sec_"));
    assert!(!valid_section_id("sec_1/../x"));
    assert!(!valid_section_id("state"));
}

#[test]
fn html_export_escapes_raw_html_and_sets_the_title() {
    let html = essay_html("# Walking & cities\n\n<script>alert(1)</script>\n\nA *real* paragraph.");
    assert!(html.contains("<title>Walking &amp; cities</title>"));
    assert!(!html.contains("<script>"));
    assert!(html.contains("&lt;script&gt;"));
    assert!(html.contains("<em>real</em>"));
}

#[tokio::test]
async fn export_writes_markdown_and_html() {
    let root = temp_dir();
    let dir = demo_project(&root).await;
    let md = root.join("out/essay.md");
    let html = root.join("out/essay.html");
    export_essay(&dir, ExportFormat::Markdown, &md).unwrap();
    export_essay(&dir, ExportFormat::Html, &html).unwrap();
    assert_eq!(
        std::fs::read_to_string(&md).unwrap(),
        std::fs::read_to_string(dir.join("essay.md")).unwrap()
    );
    assert!(std::fs::read_to_string(&html)
        .unwrap()
        .starts_with("<!DOCTYPE html>"));
    assert!(export_essay(&root, ExportFormat::Html, &html).is_err());
}
