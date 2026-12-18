import { create } from "zustand";
import type { ActiveJob, PipelineEvent, RunInput, RunSummary, Scores, Stage } from "../bindings";

export type StageState = "waiting" | "running" | "done" | "failed" | "skipped";

export interface SectionRow {
  id: string;
  title: string;
  index: number;
  cycle: number;
  scores: Scores | null;
  flags: number;
  phase: "waiting" | "drafting" | "scoring" | "revising" | "passed" | "plateau" | "failed";
}

export interface LogLine {
  at: number;
  text: string;
  tone: "plain" | "warn" | "bad" | "good";
}

export interface RunState {
  job: ActiveJob | null;
  input: RunInput | null;
  projectDir: string | null;
  startedAt: number | null;
  endedAt: number | null;
  stages: Partial<Record<Stage, StageState>>;
  order: Stage[];
  sections: SectionRow[];
  log: LogLine[];
  tokens: { prompt: number; completion: number; calls: number };
  outcome: "running" | "finished" | "failed" | "cancelled" | null;
  error: string | null;
  summary: RunSummary | null;
  begin: (input: RunInput, order: Stage[]) => void;
  setJob: (job: ActiveJob | null) => void;
  apply: (event: PipelineEvent) => void;
  reset: () => void;
}

const STAGE_NAMES: Record<Stage, string> = {
  seed: "Seed",
  research: "Research",
  verify_sources: "Check sources",
  outline: "Outline",
  outline_review: "Review outline",
  sections: "Write sections",
  assemble: "Assemble",
};

export function stageName(stage: Stage): string {
  return STAGE_NAMES[stage];
}

const empty = {
  job: null,
  input: null,
  projectDir: null,
  startedAt: null,
  endedAt: null,
  stages: {},
  order: [] as Stage[],
  sections: [] as SectionRow[],
  log: [] as LogLine[],
  tokens: { prompt: 0, completion: 0, calls: 0 },
  outcome: null,
  error: null,
  summary: null,
};

function patchSection(rows: SectionRow[], id: string, patch: Partial<SectionRow>): SectionRow[] {
  return rows.map((row) => (row.id === id ? { ...row, ...patch } : row));
}

/** Turn one event into the next run state. Pure, so it is easy to test. */
export function reduce(state: RunState, event: PipelineEvent): Partial<RunState> {
  const line = (text: string, tone: LogLine["tone"] = "plain") => [
    ...state.log,
    { at: Date.now(), text, tone },
  ];
  switch (event.type) {
    case "run_started":
      return { projectDir: event.project_dir, log: line(`Writing to ${event.project_dir}`) };
    case "stage_started":
      return {
        stages: { ...state.stages, [event.stage]: "running" },
        log: line(`${stageName(event.stage)} started`),
      };
    case "stage_finished":
      return { stages: { ...state.stages, [event.stage]: "done" } };
    case "sources_verified":
      return { log: line(event.summary) };
    case "outline_ready":
      return {
        sections: event.sections.map((title, index) => ({
          id: `sec_${String(index + 1).padStart(2, "0")}`,
          title,
          index: index + 1,
          cycle: 0,
          scores: null,
          flags: 0,
          phase: "waiting",
        })),
        log: line(
          `Outline ready: ${event.sections.length} sections` +
            (event.review_passed === false ? " (review asked for changes)" : ""),
        ),
      };
    case "section_started": {
      const known = state.sections.some((s) => s.id === event.id);
      const sections = known
        ? patchSection(state.sections, event.id, { title: event.title, phase: "drafting" })
        : [
            ...state.sections,
            { id: event.id, title: event.title, index: event.index, cycle: 0, scores: null, flags: 0, phase: "drafting" as const },
          ];
      return { sections, log: line(`Section ${event.index} of ${event.total}: ${event.title}`) };
    }
    case "drafted":
      return { sections: patchSection(state.sections, event.id, { phase: "scoring" }) };
    case "evaluated":
      return {
        sections: patchSection(state.sections, event.id, {
          scores: event.scores,
          flags: event.flags,
          cycle: event.cycle,
          phase: event.passed ? "passed" : "revising",
        }),
        log: line(
          `${event.id} scored (round ${event.cycle}): ${event.passed ? "passed" : "below the pass line"}`,
          event.passed ? "good" : "plain",
        ),
      };
    case "revised":
      return {
        sections: patchSection(state.sections, event.id, { phase: "scoring" }),
        log: line(`${event.id} rewritten`),
      };
    case "section_done":
      return {
        sections: patchSection(state.sections, event.id, {
          scores: event.scores,
          phase: event.passed ? "passed" : event.plateau ? "plateau" : "failed",
        }),
      };
    case "usage":
      return {
        tokens: { prompt: event.prompt_tokens, completion: event.completion_tokens, calls: event.calls },
      };
    case "info":
      return { log: line(event.message) };
    case "warning":
      return { log: line(event.message, "warn") };
    case "finished":
      return {
        outcome: "finished",
        summary: event.summary,
        endedAt: Date.now(),
        log: line(`Done: ${event.summary.word_count} words`, "good"),
      };
    case "failed": {
      const stages = { ...state.stages };
      if (event.stage) stages[event.stage] = "failed";
      return { outcome: "failed", error: event.message, stages, endedAt: Date.now(), log: line(event.message, "bad") };
    }
    case "cancelled":
      return { outcome: "cancelled", endedAt: Date.now(), log: line("Cancelled. Files written so far are kept.", "warn") };
  }
}

export const useRun = create<RunState>((set, get) => ({
  ...empty,
  // Called before start_run, so events that arrive before it returns land.
  begin: (input, order) => set({ ...empty, input, order, startedAt: Date.now(), outcome: "running" }),
  setJob: (job) => (job ? set({ job, projectDir: job.project_dir }) : set({ ...empty })),
  apply: (event) => set(reduce(get(), event)),
  reset: () => set({ ...empty }),
}));
