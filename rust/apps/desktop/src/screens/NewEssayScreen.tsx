import { useEffect, useMemo, useState } from "react";
import { useMutation, useQuery } from "@tanstack/react-query";
import { commands, type Problem, type RunInput } from "../bindings";
import { ErrorNote } from "../components/ErrorNote";
import { AUDIENCE_LABELS } from "../lib/format";
import { useNav } from "../lib/nav";
import { stageName, useRun } from "../lib/runStore";

const FALLBACK: RunInput = {
  seed: "",
  notes: null,
  profile: "magazine",
  audience: 3,
  target_words: 1500,
  max_cycles: 3,
  verify_sources: true,
  outline_review: true,
  double_judge: false,
};

/** Wait until the user stops typing before asking Rust for a new plan. */
function useDebounced<T>(value: T, ms: number): T {
  const [debounced, setDebounced] = useState(value);
  useEffect(() => {
    const t = setTimeout(() => setDebounced(value), ms);
    return () => clearTimeout(t);
  }, [value, ms]);
  return debounced;
}

const FIX: Partial<Record<Problem["code"], string>> = {
  missing_key: "Add a key in Settings",
  same_model: "Pick different models in Settings",
  judge_missing: "Set a judge model in Settings",
  judge_same_model: "Pick a different judge in Settings",
};

export function NewEssayScreen({ prefill }: { prefill?: Partial<RunInput> }) {
  // Wait for Settings so the form starts from the saved defaults.
  const settings = useQuery({ queryKey: ["settings"], queryFn: commands.getSettings });
  if (settings.isPending) return null;
  return <NewEssayForm prefill={prefill} defaults={settings.data?.settings.defaults} />;
}

function NewEssayForm({ prefill, defaults }: { prefill?: Partial<RunInput>; defaults?: Partial<RunInput> }) {
  const go = useNav((s) => s.go);
  const begin = useRun((s) => s.begin);
  const setJob = useRun((s) => s.setJob);
  const apply = useRun((s) => s.apply);
  const runOutcome = useRun((s) => s.outcome);
  const styles = useQuery({ queryKey: ["styles"], queryFn: commands.listStyles });

  const [input, setInput] = useState<RunInput>(() => ({ ...FALLBACK, ...defaults, ...prefill }));
  const [touched, setTouched] = useState(false);


  const set = <K extends keyof RunInput>(key: K, value: RunInput[K]) => {
    setTouched(true);
    setInput((cur) => ({ ...cur, [key]: value }));
  };

  const checked = useDebounced(input, 350);
  const plan = useQuery({ queryKey: ["plan", checked], queryFn: () => commands.planRun(checked) });
  const problems = useQuery({ queryKey: ["preflight", checked], queryFn: () => commands.preflight(checked) });
  const fresh = checked === input;
  const list = problems.data ?? [];
  // An empty seed is the normal starting state, not something to warn about.
  const shown = list.filter((p) => p.code !== "empty_seed" || touched);
  const fieldProblem = (field: string) => shown.find((p) => p.field === field);

  const start = useMutation({
    mutationFn: async () => {
      const order = plan.data?.stages ?? [];
      begin(input, order);
      try {
        const job = await commands.startRun(input, apply);
        setJob(job);
        return job;
      } catch (error) {
        setJob(null);
        throw error;
      }
    },
    onSuccess: () => go({ name: "run" }),
  });

  const busy = runOutcome === "running";
  const canStart = fresh && problems.isSuccess && list.length === 0 && !start.isPending && !busy;
  const style = useMemo(
    () => styles.data?.find((s) => s.name === input.profile),
    [styles.data, input.profile],
  );

  return (
    <div className="mx-auto grid max-w-6xl gap-8 px-8 py-7 lg:grid-cols-[minmax(0,1fr)_20rem]">
      <form
        className="grid gap-6"
        onSubmit={(e) => {
          e.preventDefault();
          if (canStart) start.mutate();
        }}
      >
        <h1 className="text-2xl">New essay</h1>

        <div>
          <label className="label" htmlFor="seed">
            What should the essay be about?
          </label>
          <textarea
            id="seed"
            className="field min-h-28 font-[family-name:var(--font-prose)] text-[16px]"
            placeholder="One sentence to one paragraph. For example: Why do some cities stay walkable while others give up on pavements?"
            value={input.seed}
            onChange={(e) => set("seed", e.target.value)}
            aria-invalid={Boolean(fieldProblem("seed"))}
          />
          {fieldProblem("seed") && <p className="mt-1 text-mark">{fieldProblem("seed")?.message}</p>}
        </div>

        <div>
          <label className="label" htmlFor="notes">
            Notes for the writer <span className="hint font-normal">(optional)</span>
          </label>
          <textarea
            id="notes"
            className="field min-h-20"
            placeholder="Angles to take, sources you want used, things to avoid."
            value={input.notes ?? ""}
            onChange={(e) => set("notes", e.target.value || null)}
          />
        </div>

        <fieldset>
          <legend className="label">Style</legend>
          {styles.error && <ErrorNote error={styles.error} />}
          <div className="grid gap-2 sm:grid-cols-2 xl:grid-cols-3">
            {(styles.data ?? []).map((s) => {
              const selected = s.name === input.profile;
              return (
                <label
                  key={s.name}
                  className={`cursor-pointer rounded-md border bg-sheet p-3 ${
                    selected ? "border-pencil ring-2 ring-pencil-soft" : "border-rule hover:border-graphite"
                  }`}
                >
                  <input
                    type="radio"
                    name="profile"
                    value={s.name}
                    checked={selected}
                    onChange={() => set("profile", s.name)}
                    className="sr-only"
                  />
                  <span className="block font-semibold capitalize">{s.name.replace("-", " ")}</span>
                  <span className="hint block">{s.use_case}</span>
                </label>
              );
            })}
          </div>
          {style && style.key_traits.length > 0 && (
            <ul className="hint mt-2 list-disc pl-5">
              {style.key_traits.slice(0, 3).map((t) => (
                <li key={t}>{t}</li>
              ))}
            </ul>
          )}
        </fieldset>

        <div className="grid gap-6 sm:grid-cols-2">
          <div>
            <label className="label" htmlFor="audience">
              Reader: {AUDIENCE_LABELS[input.audience - 1]}
            </label>
            <input
              id="audience"
              type="range"
              min={1}
              max={5}
              step={1}
              value={input.audience}
              onChange={(e) => set("audience", Number(e.target.value))}
              className="w-full accent-[var(--color-pencil)]"
            />
            <div className="hint flex justify-between">
              <span>General</span>
              <span>Expert</span>
            </div>
          </div>
          <div>
            <label className="label" htmlFor="words">
              Length in words
            </label>
            <input
              id="words"
              type="number"
              min={300}
              max={20000}
              step={100}
              className="field tabular-nums"
              value={input.target_words}
              onChange={(e) => set("target_words", Number(e.target.value))}
              aria-invalid={Boolean(fieldProblem("target_words"))}
            />
            {fieldProblem("target_words") && <p className="mt-1 text-mark">{fieldProblem("target_words")?.message}</p>}
          </div>
        </div>

        <details className="sheet px-4 py-3">
          <summary className="cursor-pointer font-semibold">More options</summary>
          <div className="mt-4 grid gap-4 sm:grid-cols-2">
            <div>
              <label className="label" htmlFor="cycles">
                Rewrites per section, at most
              </label>
              <input
                id="cycles"
                type="number"
                min={1}
                max={10}
                className="field w-24 tabular-nums"
                value={input.max_cycles}
                onChange={(e) => set("max_cycles", Number(e.target.value))}
              />
            </div>
            <div className="grid content-start gap-2">
              <Check label="Check sources against Crossref" checked={input.verify_sources} onChange={(v) => set("verify_sources", v)} />
              <Check label="Review the outline before writing" checked={input.outline_review} onChange={(v) => set("outline_review", v)} />
              <Check label="Score with a second judge model" checked={input.double_judge} onChange={(v) => set("double_judge", v)} />
            </div>
          </div>
        </details>

        {shown.length > 0 && (
          <ul className="grid gap-1.5" aria-label="Fix before starting">
            {shown.map((p) => (
              <li key={p.code} className="flex flex-wrap items-baseline gap-x-3 rounded-md bg-mark-soft px-3 py-2">
                <span>{p.message}</span>
                {FIX[p.code] && (
                  <button type="button" className="btn-link" onClick={() => go({ name: "settings" })}>
                    {FIX[p.code]}
                  </button>
                )}
              </li>
            ))}
          </ul>
        )}
        {start.error && <ErrorNote error={start.error} title="The essay didn't start" />}
        {busy && <p className="hint">Another essay is being written. Start this one when it finishes.</p>}

        <div>
          <button type="submit" className="btn btn-primary px-5 py-2 text-[15px]" disabled={!canStart}>
            {start.isPending ? "Starting…" : "Start writing"}
          </button>
        </div>
      </form>

      <aside className="sheet h-fit p-4 lg:sticky lg:top-7" aria-label="Plan">
        <h2 className="mb-3 text-lg">The plan</h2>
        {plan.data ? (
          <div className="grid gap-4">
            <ol className="grid gap-1">
              {plan.data.stages.map((stage, i) => (
                <li key={stage} className="flex gap-2">
                  <span className="hint w-4 text-right tabular-nums">{i + 1}</span>
                  {stageName(stage)}
                </li>
              ))}
            </ol>
            <dl className="grid grid-cols-[auto_1fr] gap-x-3 gap-y-1">
              {plan.data.models.map((m) => (
                <div key={m.role} className="contents">
                  <dt className="hint capitalize">{m.role}</dt>
                  <dd className="truncate" title={m.model ?? ""}>
                    {m.model ?? "not set"}
                  </dd>
                </div>
              ))}
            </dl>
            <p className="hint">
              Up to {plan.data.max_calls_per_section} model calls per section. Saved in
              <span className="mt-0.5 block break-all text-ink">{plan.data.project_dir}</span>
            </p>
          </div>
        ) : (
          plan.error ? <ErrorNote error={plan.error} /> : <p className="hint">Working out the plan…</p>
        )}
      </aside>
    </div>
  );
}

function Check({ label, checked, onChange }: { label: string; checked: boolean; onChange: (v: boolean) => void }) {
  return (
    <label className="flex items-center gap-2">
      <input
        type="checkbox"
        checked={checked}
        onChange={(e) => onChange(e.target.checked)}
        className="h-4 w-4 accent-[var(--color-pencil)]"
      />
      {label}
    </label>
  );
}
