// Types and calls for the Rust commands in src-tauri/src/commands.rs.
//
// These are written by hand: tauri-specta, which would generate them, is
// still a release candidate. Keep each type in step with its Rust struct
// (field names are the serde names, snake_case).

import { Channel, invoke } from "@tauri-apps/api/core";

// ---------------------------------------------------------------- pipeline

export type Stage =
  | "seed"
  | "research"
  | "verify_sources"
  | "outline"
  | "outline_review"
  | "sections"
  | "assemble";

export interface Scores {
  accuracy: number;
  coherence: number;
  style: number;
  source_integrity: number;
}

export interface RunSummary {
  project_dir: string;
  word_count: number;
  target_words: number;
  overall_score: number | null;
  sections: number;
  sections_passed: number;
  plateau_detected: boolean;
  style_summary: string;
  prompt_tokens: number;
  completion_tokens: number;
  calls: number;
}

export type PipelineEvent =
  | { type: "run_started"; project_dir: string; profile: string; target_words: number }
  | { type: "stage_started"; stage: Stage }
  | { type: "stage_finished"; stage: Stage }
  | { type: "sources_verified"; total: number; verified: number; summary: string }
  | { type: "outline_ready"; sections: string[]; review_passed: boolean | null }
  | { type: "section_started"; id: string; title: string; index: number; total: number }
  | { type: "drafted"; id: string }
  | { type: "evaluated"; id: string; cycle: number; scores: Scores; passed: boolean; flags: number }
  | { type: "revised"; id: string; cycle: number }
  | { type: "section_done"; id: string; passed: boolean; plateau: boolean; cycles: number; scores: Scores }
  | { type: "usage"; prompt_tokens: number; completion_tokens: number; calls: number }
  | { type: "info"; message: string }
  | { type: "warning"; message: string }
  | { type: "finished"; summary: RunSummary }
  | { type: "failed"; stage: Stage | null; message: string }
  | { type: "cancelled"; stage: Stage | null };

export interface RunInput {
  seed: string;
  notes: string | null;
  profile: string;
  audience: number;
  target_words: number;
  max_cycles: number;
  verify_sources: boolean;
  outline_review: boolean;
  double_judge: boolean;
}

export type ProblemCode =
  | "missing_key"
  | "empty_seed"
  | "profile_not_found"
  | "audience_out_of_range"
  | "words_out_of_range"
  | "cycles_out_of_range"
  | "same_model"
  | "judge_missing"
  | "judge_same_model"
  | "folder_not_empty"
  | "folder_not_writable";

export interface Problem {
  code: ProblemCode;
  field: string;
  message: string;
}

export interface ModelRoute {
  role: string;
  model: string | null;
}

export interface RunPlan {
  seed: string;
  profile: string;
  profile_use_case: string;
  audience: number;
  target_words: number;
  project_dir: string;
  max_cycles: number;
  verify_sources: boolean;
  outline_review: boolean;
  double_judge: boolean;
  stages: Stage[];
  models: ModelRoute[];
  max_calls_per_section: number;
}

export interface Thresholds {
  accuracy: number | null;
  coherence: number;
  style: number;
  source_integrity: number | null;
}

export interface StyleInfo {
  name: string;
  use_case: string;
  key_traits: string[];
  thresholds: Thresholds;
}

// ---------------------------------------------------------------- projects

export type Severity = "critical" | "major" | "minor";
export type ClaimStatus = "supported" | "partial" | "unsupported";

export interface HallucinationFlag {
  claim: string;
  severity: Severity;
  note: string;
}

export interface ClaimSupport {
  claim: string;
  source_id: string | null;
  status: ClaimStatus;
  note: string;
}

export interface StyleMetrics {
  words: number;
  sentences: number;
  avg_sentence_length: number;
  sentence_length_stddev: number;
  flesch_reading_ease: number;
  passive_ratio: number;
  hedge_count: number;
  nominalization_count: number;
  first_person_count: number;
  contraction_count: number;
  adverb_ly_count: number;
  unique_word_ratio: number;
}

export interface SectionState {
  id: string;
  title: string;
  status: "pending" | "drafted" | "complete";
  scores: Scores;
  revision_cycles: number;
  hallucination_flags: HallucinationFlag[];
  claims: ClaimSupport[];
  style_metrics: StyleMetrics | null;
  last_notes?: string;
  edited?: boolean;
}

export interface ProjectState {
  phase: string;
  style_profile: string;
  audience_level: number;
  target_words: number;
  sections: SectionState[];
  overall_score: number | null;
  word_count: number | null;
  seed?: string;
  title?: string;
  status?: "running" | "complete" | "cancelled" | "failed";
  failed_stage?: string;
  error?: string;
}

export interface Source {
  id: string;
  type: string;
  title: string;
  authors: string[];
  year: number | null;
  doi: string | null;
  url: string | null;
  key_quote: string | null;
  verified: boolean;
  verification_source?: string | null;
  verification_detail?: string | null;
}

export interface OutlineReview {
  thesis: number;
  structure: number;
  source_coverage: number;
  counterargument: number;
  overall: string;
  issues: string[];
  notes: string;
}

export type ProjectStatus = "running" | "complete" | "cancelled" | "failed" | "incomplete";

export interface ProjectSummary {
  dir: string;
  name: string;
  title: string;
  style: string;
  status: ProjectStatus;
  failed_stage: string | null;
  overall_score: number | null;
  word_count: number | null;
  target_words: number;
  sections: number;
  updated_unix: number | null;
}

export interface SectionDetail {
  id: string;
  title: string;
  text: string;
  state: SectionState | null;
  versions: number[];
}

export interface ProjectDetail {
  summary: ProjectSummary;
  seed_md: string | null;
  research_md: string | null;
  outline_md: string | null;
  outline_review: OutlineReview | null;
  sources: { sources: Source[] };
  state: ProjectState | null;
  sections: SectionDetail[];
  essay_md: string | null;
  essay_metrics: StyleMetrics | null;
  panel_md: string | null;
  improvements_md: string | null;
}

export interface EvaluationResult extends Scores {
  overall: string;
  hallucination_flags: HallucinationFlag[];
  claims: ClaimSupport[];
  notes: string;
}

// ---------------------------------------------------------------- app

export type JobKind = "run" | "evaluate" | "revise" | "panel" | "improve";

export interface ActiveJob {
  id: number;
  kind: JobKind;
  project_dir: string;
  section: string | null;
  started_unix: number;
}

export interface RunStatusEvent {
  job: ActiveJob | null;
  outcome: "finished" | "failed" | "cancelled" | null;
  kind: JobKind;
  project_dir: string;
}

export type KeySource = "credential_manager" | "environment" | "dot_env" | "none";

export interface KeyStatus {
  present: boolean;
  source: KeySource;
  store_error: string | null;
  /** The credential store's name here, e.g. "the macOS Keychain". */
  store_name: string;
  /** The .env file read when the store can't be used. */
  env_file: string | null;
}

export type KeyTest =
  | { outcome: "accepted" }
  | { outcome: "rejected" }
  | { outcome: "unreachable"; message: string }
  | { outcome: "no_key" };

export interface RunDefaults {
  profile: string;
  audience: number;
  target_words: number;
  max_cycles: number;
  verify_sources: boolean;
  outline_review: boolean;
  double_judge: boolean;
}

export interface Settings {
  projects_dir: string | null;
  writer_model: string | null;
  editor_model: string | null;
  judge_model: string | null;
  crossref_email: string | null;
  defaults: RunDefaults;
  demo_mode: boolean;
}

export interface SettingsView {
  settings: Settings;
  default_models: { writer: string | null; editor: string | null; judge: string | null };
  default_projects_dir: string;
  projects_root: string;
}

export type ExportFormat = "markdown" | "html";

/** Every command error: branch on `kind`. */
export type AppError =
  | { kind: "missing_key"; message: string }
  | { kind: "key_rejected"; message: string }
  | { kind: "rate_limited"; message: string }
  | { kind: "provider_unavailable"; message: string }
  | { kind: "network"; message: string }
  | { kind: "invalid_input"; message: string; field: string | null }
  | { kind: "profile_not_found"; message: string }
  | { kind: "io"; path: string | null; message: string }
  | { kind: "busy"; message: string }
  | { kind: "cancelled" }
  | { kind: "internal"; message: string };

/** Turn whatever a failed call threw into an AppError. */
export function toAppError(error: unknown): AppError {
  if (error && typeof error === "object" && "kind" in error) {
    return error as AppError;
  }
  return { kind: "internal", message: String(error) };
}

export function errorMessage(error: unknown): string {
  const e = toAppError(error);
  return e.kind === "cancelled" ? "Cancelled." : e.message;
}

// ---------------------------------------------------------------- calls

type OnEvent = (event: PipelineEvent) => void;

function channel(onEvent: OnEvent): Channel<PipelineEvent> {
  const ch = new Channel<PipelineEvent>();
  ch.onmessage = onEvent;
  return ch;
}

export const commands = {
  listStyles: () => invoke<StyleInfo[]>("list_styles"),
  planRun: (input: RunInput) => invoke<RunPlan>("plan_run", { input }),
  preflight: (input: RunInput) => invoke<Problem[]>("preflight", { input }),
  startRun: (input: RunInput, onEvent: OnEvent) =>
    invoke<ActiveJob>("start_run", { input, onEvent: channel(onEvent) }),
  cancelRun: (id: number | null) => invoke<boolean>("cancel_run", { id }),
  activeRun: () => invoke<ActiveJob | null>("active_run"),
  listProjects: () => invoke<ProjectSummary[]>("list_projects"),
  loadProject: (dir: string) => invoke<ProjectDetail>("load_project", { dir }),
  readRevision: (dir: string, section: string, version: number) =>
    invoke<string>("read_revision", { dir, section, version }),
  saveSection: (dir: string, section: string, text: string) =>
    invoke<SectionState>("save_section", { dir, section, text }),
  evaluateSection: (dir: string, section: string, onEvent: OnEvent) =>
    invoke<EvaluationResult>("evaluate_section", { dir, section, onEvent: channel(onEvent) }),
  reviseSection: (dir: string, section: string, feedback: string, onEvent: OnEvent) =>
    invoke<string>("revise_section", { dir, section, feedback, onEvent: channel(onEvent) }),
  runPanel: (dir: string, onEvent: OnEvent) =>
    invoke<string>("run_panel", { dir, onEvent: channel(onEvent) }),
  runImprove: (dir: string, onEvent: OnEvent) =>
    invoke<string>("run_improve", { dir, onEvent: channel(onEvent) }),
  exportEssay: (dir: string, format: ExportFormat, dest: string) =>
    invoke<string>("export_essay", { dir, format, dest }),
  deleteProject: (dir: string) => invoke<void>("delete_project", { dir }),
  setApiKey: (key: string) => invoke<KeyStatus>("set_api_key", { key }),
  hasApiKey: () => invoke<KeyStatus>("has_api_key"),
  deleteApiKey: () => invoke<KeyStatus>("delete_api_key"),
  testApiKey: () => invoke<KeyTest>("test_api_key"),
  getSettings: () => invoke<SettingsView>("get_settings"),
  saveSettings: (settings: Settings) => invoke<SettingsView>("save_settings", { settings }),
  confirmQuit: () => invoke<void>("confirm_quit"),
};
