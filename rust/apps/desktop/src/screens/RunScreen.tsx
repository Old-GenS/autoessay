import { useEffect, useState } from "react";
import { useMutation, useQuery } from "@tanstack/react-query";
import { revealItemInDir } from "@tauri-apps/plugin-opener";
import { commands, type Stage } from "../bindings";
import { ErrorNote } from "../components/ErrorNote";
import { ScoreMarks } from "../components/ScoreMarks";
import { StageStepper } from "../components/StageStepper";
import { fmtElapsed, fmtTokens } from "../lib/format";
import { revealLabel } from "../lib/platform";
import { useNav } from "../lib/nav";
import { stageName, useRun, type SectionRow } from "../lib/runStore";

const PHASE: Record<SectionRow["phase"], string> = {
  waiting: "Waiting",
  drafting: "Drafting",
  scoring: "Scoring",
  revising: "Rewriting",
  passed: "Passed",
  plateau: "Stopped improving",
  failed: "Below the pass line",
};

const TONE: Record<SectionRow["phase"], string> = {
  waiting: "text-graphite",
  drafting: "text-pencil",
  scoring: "text-pencil",
  revising: "text-pencil",
  passed: "text-pass",
  plateau: "text-mark",
  failed: "text-mark",
};

/** Ticks once a second while the run is going, so elapsed time moves. */
function useNow(active: boolean): number {
  const [now, setNow] = useState(() => Date.now());
  useEffect(() => {
    if (!active) return;
    const t = setInterval(() => setNow(Date.now()), 1000);
    return () => clearInterval(t);
  }, [active]);
  return now;
}

export function RunScreen() {
  const go = useNav((s) => s.go);
  const run = useRun();
  const styles = useQuery({ queryKey: ["styles"], queryFn: commands.listStyles });
  const thresholds = styles.data?.find((s) => s.name === run.input?.profile)?.thresholds ?? null;
  const running = run.outcome === "running";
  const now = useNow(running);
  const [showLog, setShowLog] = useState(false);

  const cancel = useMutation({ mutationFn: () => commands.cancelRun(run.job?.id ?? null) });

  if (!run.outcome) {
    return (
      <div className="mx-auto max-w-3xl px-8 py-16 text-center">
        <p className="font-[family-name:var(--font-prose)] text-lg">No essay is being written.</p>
        <button className="btn btn-primary mt-4" onClick={() => go({ name: "new" })}>
          New essay
        </button>
      </div>
    );
  }

  const elapsed = run.startedAt ? (run.endedAt ?? now) - run.startedAt : 0;
  const failedStage = Object.entries(run.stages).find(([, s]) => s === "failed")?.[0];

  return (
    <div className="mx-auto max-w-5xl px-8 py-7">
      <header className="mb-5 flex items-start justify-between gap-6">
        <div className="min-w-0">
          <h1 className="truncate text-2xl">{run.input?.seed || "New essay"}</h1>
          <p className="hint mt-1">
            {run.input?.profile} style, about {run.input?.target_words} words
          </p>
        </div>
        {running ? (
          <button className="btn btn-danger shrink-0" disabled={cancel.isPending} onClick={() => cancel.mutate()}>
            {cancel.isPending ? "Stopping…" : "Stop writing"}
          </button>
        ) : (
          run.projectDir && (
            <button
              className="btn btn-primary shrink-0"
              onClick={() => go({ name: "project", dir: run.projectDir as string })}
            >
              Open the essay
            </button>
          )
        )}
      </header>

      <section className="sheet mb-4 px-5 py-4">
        <StageStepper order={run.order} stages={run.stages} />
      </section>

      {run.outcome === "finished" && run.summary && (
        <div className="mb-4 rounded-md border border-pass/40 bg-pass-soft px-4 py-3">
          <p className="font-semibold">
            Finished: {run.summary.word_count} words, {run.summary.sections_passed} of {run.summary.sections} sections
            passed.
          </p>
          {run.summary.plateau_detected && (
            <p className="mt-1">Some sections stopped improving before they reached the pass line.</p>
          )}
        </div>
      )}
      {run.outcome === "failed" && (
        <div className="mb-4">
          <ErrorNote
            error={{ kind: "internal", message: run.error ?? "The run failed." }}
            title={failedStage ? `Stopped at ${stageName(failedStage as Stage)}` : "The run failed"}
          />
          <p className="hint mt-2">The files written before it stopped are kept in the essay's folder.</p>
        </div>
      )}
      {run.outcome === "cancelled" && (
        <p className="mb-4 rounded-md border border-rule bg-sheet px-4 py-3">
          You stopped this run. The files written so far are kept.
        </p>
      )}
      {cancel.error && <ErrorNote error={cancel.error} title="Couldn't stop the run" />}

      <section className="sheet mb-4">
        <h2 className="border-b border-rule px-5 py-2.5 text-base">Sections</h2>
        {run.sections.length === 0 ? (
          <p className="hint px-5 py-4">Sections appear here once the outline is ready.</p>
        ) : (
          <ol>
            <li
              aria-hidden
              className="hint grid grid-cols-[2rem_minmax(0,1fr)_9rem_minmax(16rem,20rem)] gap-3 border-b border-rule/60 px-5 py-1.5"
            >
              <span />
              <span />
              <span />
              <span className="grid grid-cols-4 gap-3">
                <span>Accuracy</span>
                <span>Coherence</span>
                <span>Style</span>
                <span>Sources</span>
              </span>
            </li>
            {run.sections.map((s) => (
              <li
                key={s.id}
                className="grid grid-cols-[2rem_minmax(0,1fr)_9rem_minmax(16rem,20rem)] items-center gap-3 border-b border-rule/60 px-5 py-3 last:border-0"
              >
                <span className="text-graphite tabular-nums">{s.index}</span>
                <span className="truncate font-[family-name:var(--font-prose)] text-[15px]" title={s.title}>
                  {s.title}
                </span>
                <span className={`text-sm ${TONE[s.phase]}`}>
                  {PHASE[s.phase]}
                  {s.cycle > 1 ? ` (round ${s.cycle})` : ""}
                  {s.flags > 0 ? `, ${s.flags} flagged` : ""}
                </span>
                <ScoreMarks scores={s.scores} thresholds={thresholds} compact />
              </li>
            ))}
          </ol>
        )}
      </section>

      <section className="sheet">
        <button
          className="flex w-full items-center justify-between px-5 py-2.5 text-left"
          aria-expanded={showLog}
          onClick={() => setShowLog((v) => !v)}
        >
          <span className="font-[family-name:var(--font-prose)] text-base font-semibold">What happened</span>
          <span className="hint">{showLog ? "Hide" : `Show ${run.log.length} lines`}</span>
        </button>
        {showLog && (
          <ol className="max-h-72 overflow-y-auto border-t border-rule px-5 py-3 text-sm" aria-live="polite">
            {run.log.map((l, i) => (
              <li
                key={i}
                className={
                  l.tone === "bad" ? "text-mark" : l.tone === "warn" ? "text-mark/80" : l.tone === "good" ? "text-pass" : ""
                }
              >
                <span className="hint mr-2 tabular-nums">{new Date(l.at).toLocaleTimeString()}</span>
                {l.text}
              </li>
            ))}
          </ol>
        )}
      </section>

      <footer className="hint mt-4 flex flex-wrap gap-x-6 gap-y-1">
        <span>{fmtElapsed(elapsed)}</span>
        <span>
          {fmtTokens(run.tokens.prompt + run.tokens.completion)} tokens in {run.tokens.calls} calls
        </span>
        {run.projectDir && (
          <button className="btn-link" onClick={() => void revealItemInDir(run.projectDir as string)}>
            {revealLabel()}
          </button>
        )}
      </footer>
    </div>
  );
}
