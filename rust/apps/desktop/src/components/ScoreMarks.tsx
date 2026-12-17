import type { Scores, Thresholds } from "../bindings";
import { fmtScore } from "../lib/format";

const ROWS: { key: keyof Scores; label: string }[] = [
  { key: "accuracy", label: "Accuracy" },
  { key: "coherence", label: "Coherence" },
  { key: "style", label: "Style" },
  { key: "source_integrity", label: "Sources" },
];

/**
 * The four scores, each marked on a 0 to 10 rule with the style's pass line
 * drawn across it in blue pencil. A score below its line is marked in red.
 */
export function ScoreMarks({
  scores,
  thresholds,
  compact = false,
}: {
  scores: Scores | null;
  thresholds?: Thresholds | null;
  compact?: boolean;
}) {
  return (
    <div className={compact ? "grid grid-cols-4 gap-3" : "grid gap-1.5"}>
      {ROWS.map(({ key, label }) => {
        const value = scores ? scores[key] : null;
        const line = thresholds ? thresholds[key] : null;
        const scored = line !== null || !thresholds;
        const below = value != null && line != null && value < line;
        return (
          <div key={key} className={compact ? "" : "grid grid-cols-[6.5rem_1fr_2.5rem] items-center gap-2"}>
            {/* In compact rows the labels sit in a header or the meter's name. */}
            <span className={compact ? "sr-only" : "hint"}>{label}</span>
            <div
              className="relative h-2.5 rounded-full bg-desk"
              role="meter"
              aria-label={label}
              aria-valuemin={0}
              aria-valuemax={10}
              aria-valuenow={value ?? undefined}
              title={
                `${label} ${scored ? fmtScore(value) : "not scored for this style"}` +
                (line != null ? `, pass line ${line}` : "")
              }
            >
              {value != null && scored && (
                <div
                  className={`absolute inset-y-0 left-0 rounded-full ${below ? "bg-mark" : "bg-ink/70"}`}
                  style={{ width: `${Math.min(100, value * 10)}%` }}
                />
              )}
              {line != null && (
                <div
                  className="absolute -inset-y-1 w-[3px] -translate-x-1/2 rounded bg-pencil"
                  style={{ left: `${line * 10}%` }}
                />
              )}
            </div>
            {!compact && (
              <span className={`text-right tabular-nums ${below ? "text-mark font-semibold" : ""}`}>
                {scored ? fmtScore(value) : "n/a"}
              </span>
            )}
          </div>
        );
      })}
    </div>
  );
}
