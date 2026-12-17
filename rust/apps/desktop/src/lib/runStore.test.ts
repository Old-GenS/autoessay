import { beforeEach, describe, expect, it } from "vitest";
import type { PipelineEvent, RunInput, Scores } from "../bindings";
import { reduce, useRun } from "./runStore";

const input: RunInput = {
  seed: "Why cities plant trees",
  notes: null,
  profile: "magazine",
  audience: 3,
  target_words: 1500,
  max_cycles: 3,
  verify_sources: true,
  outline_review: true,
  double_judge: false,
};

const good: Scores = { accuracy: 9, coherence: 9, style: 9, source_integrity: 9 };
const weak: Scores = { accuracy: 6, coherence: 7, style: 7, source_integrity: 6 };

function play(events: PipelineEvent[]) {
  const { begin, apply } = useRun.getState();
  begin(input, ["seed", "research", "outline", "sections", "assemble"]);
  events.forEach(apply);
  return useRun.getState();
}

describe("run store", () => {
  beforeEach(() => useRun.getState().reset());

  it("marks stages as they start and finish", () => {
    const s = play([
      { type: "stage_started", stage: "seed" },
      { type: "stage_finished", stage: "seed" },
      { type: "stage_started", stage: "research" },
    ]);
    expect(s.stages).toEqual({ seed: "done", research: "running" });
    expect(s.outcome).toBe("running");
  });

  it("builds section rows from the outline and follows each through scoring", () => {
    const s = play([
      { type: "outline_ready", sections: ["Shade", "Cost"], review_passed: true },
      { type: "section_started", id: "sec_01", title: "Shade", index: 1, total: 2 },
      { type: "drafted", id: "sec_01" },
      { type: "evaluated", id: "sec_01", cycle: 1, scores: weak, passed: false, flags: 2 },
      { type: "revised", id: "sec_01", cycle: 1 },
      { type: "evaluated", id: "sec_01", cycle: 2, scores: good, passed: true, flags: 0 },
      { type: "section_done", id: "sec_01", passed: true, plateau: false, cycles: 2, scores: good },
    ]);
    expect(s.sections.map((r) => r.id)).toEqual(["sec_01", "sec_02"]);
    expect(s.sections[0]).toMatchObject({ phase: "passed", cycle: 2, scores: good, flags: 0 });
    expect(s.sections[1]).toMatchObject({ phase: "waiting", scores: null });
  });

  it("marks a section that stopped improving", () => {
    const s = play([
      { type: "section_started", id: "sec_01", title: "Shade", index: 1, total: 1 },
      { type: "section_done", id: "sec_01", passed: false, plateau: true, cycles: 3, scores: weak },
    ]);
    expect(s.sections[0].phase).toBe("plateau");
  });

  it("records a failure with its stage and message", () => {
    const s = play([
      { type: "stage_started", stage: "research" },
      { type: "failed", stage: "research", message: "OpenRouter turned the key down." },
    ]);
    expect(s.outcome).toBe("failed");
    expect(s.error).toBe("OpenRouter turned the key down.");
    expect(s.stages.research).toBe("failed");
    expect(s.endedAt).not.toBeNull();
  });

  it("keeps the latest usage totals and the summary", () => {
    const summary = {
      project_dir: "C:/essays/trees",
      word_count: 1480,
      target_words: 1500,
      overall_score: 8.9,
      sections: 2,
      sections_passed: 2,
      plateau_detected: false,
      style_summary: "",
      prompt_tokens: 10,
      completion_tokens: 20,
      calls: 3,
    };
    const s = play([
      { type: "usage", prompt_tokens: 5, completion_tokens: 5, calls: 1 },
      { type: "usage", prompt_tokens: 10, completion_tokens: 20, calls: 3 },
      { type: "finished", summary },
    ]);
    expect(s.tokens).toEqual({ prompt: 10, completion: 20, calls: 3 });
    expect(s.outcome).toBe("finished");
    expect(s.summary).toEqual(summary);
  });

  it("reduce is pure", () => {
    const before = useRun.getState();
    reduce(before, { type: "info", message: "hello" });
    expect(useRun.getState().log).toHaveLength(0);
  });
});
