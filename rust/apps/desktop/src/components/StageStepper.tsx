import type { Stage } from "../bindings";
import { stageName, type StageState } from "../lib/runStore";

const MARK: Record<StageState, string> = {
  waiting: "border-rule text-graphite",
  running: "border-pencil bg-pencil text-white animate-pulse",
  done: "border-pencil bg-pencil-soft text-pencil",
  failed: "border-mark bg-mark text-white",
  skipped: "border-rule text-graphite line-through",
};

/** The run's stages in order, with the current one marked. */
export function StageStepper({
  order,
  stages,
}: {
  order: Stage[];
  stages: Partial<Record<Stage, StageState>>;
}) {
  return (
    <ol className="flex flex-wrap items-center gap-x-2 gap-y-2">
      {order.map((stage, i) => {
        const state = stages[stage] ?? "waiting";
        return (
          <li key={stage} className="flex items-center gap-2" aria-current={state === "running" ? "step" : undefined}>
            <span
              className={`grid h-6 w-6 place-items-center rounded-full border text-xs font-semibold ${MARK[state]}`}
            >
              {state === "done" ? "✓" : i + 1}
            </span>
            <span className={state === "running" ? "font-semibold" : state === "waiting" ? "text-graphite" : ""}>
              {stageName(stage)}
            </span>
            {i < order.length - 1 && <span className="mx-1 h-px w-6 bg-rule" aria-hidden />}
          </li>
        );
      })}
    </ol>
  );
}
