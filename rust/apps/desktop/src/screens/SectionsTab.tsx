import { useMemo, useState } from "react";
import { useMutation, useQuery, useQueryClient } from "@tanstack/react-query";
import CodeMirror, { EditorView } from "@uiw/react-codemirror";
import { markdown } from "@codemirror/lang-markdown";
import { diffWords } from "diff";
import { commands, type ProjectDetail, type SectionDetail } from "../bindings";
import { ErrorNote } from "../components/ErrorNote";
import { ScoreMarks } from "../components/ScoreMarks";

const SEVERITY_TONE = { critical: "text-mark font-semibold", major: "text-mark", minor: "text-graphite" };
const CLAIM_TONE = { supported: "text-pass", partial: "text-graphite", unsupported: "text-mark" };

export function SectionsTab({ detail }: { detail: ProjectDetail }) {
  const [selected, setSelected] = useState(detail.sections[0]?.id ?? null);
  const styles = useQuery({ queryKey: ["styles"], queryFn: commands.listStyles });
  const thresholds = styles.data?.find((s) => s.name === detail.summary.style)?.thresholds ?? null;
  const section = detail.sections.find((s) => s.id === selected) ?? null;

  if (detail.sections.length === 0) {
    return <p className="sheet px-6 py-10 text-center">No sections have been written yet.</p>;
  }

  return (
    <div className="grid grid-cols-[15rem_minmax(0,1fr)] gap-5">
      <nav className="sheet h-fit py-1" aria-label="Sections">
        <p className="hint px-3 pt-1.5 pb-1">Bars: accuracy, coherence, style, sources</p>
        <ol>
          {detail.sections.map((s, i) => (
            <li key={s.id}>
              <button
                className={`grid w-full grid-cols-[1.5rem_1fr] gap-1 px-3 py-2 text-left ${
                  s.id === selected ? "bg-pencil-soft" : "hover:bg-desk/50"
                }`}
                aria-current={s.id === selected}
                onClick={() => setSelected(s.id)}
              >
                <span className="text-graphite tabular-nums">{i + 1}</span>
                <span className="min-w-0">
                  <span className="block truncate">{s.title}</span>
                  <span className="mt-1 block">
                    <ScoreMarks scores={s.state?.scores ?? null} thresholds={thresholds} compact />
                  </span>
                </span>
              </button>
            </li>
          ))}
        </ol>
      </nav>
      {section && (
        <SectionEditor key={section.id} dir={detail.summary.dir} section={section} thresholds={thresholds} />
      )}
    </div>
  );
}

function SectionEditor({
  dir,
  section,
  thresholds,
}: {
  dir: string;
  section: SectionDetail;
  thresholds: Parameters<typeof ScoreMarks>[0]["thresholds"];
}) {
  const queryClient = useQueryClient();
  const [text, setText] = useState(section.text);
  const [feedback, setFeedback] = useState("");
  const [compare, setCompare] = useState<number | null>(null);
  const active = useQuery({ queryKey: ["active"], queryFn: commands.activeRun });
  const dirty = text !== section.text;
  const refresh = () => {
    void queryClient.invalidateQueries({ queryKey: ["project", dir] });
    void queryClient.invalidateQueries({ queryKey: ["active"] });
  };

  const saveEdit = useMutation({ mutationFn: () => commands.saveSection(dir, section.id, text), onSuccess: refresh });
  const evaluate = useMutation({
    mutationFn: () => commands.evaluateSection(dir, section.id, () => {}),
    onSettled: refresh,
  });
  const revise = useMutation({
    mutationFn: () => commands.reviseSection(dir, section.id, feedback.trim(), () => {}),
    onSuccess: (next) => {
      setText(next);
      setFeedback("");
    },
    onSettled: refresh,
  });

  const pending = saveEdit.isPending || evaluate.isPending || revise.isPending;
  const busy = pending || Boolean(active.data);
  const state = section.state;

  return (
    <div className="grid min-w-0 gap-4">
      <section className="sheet">
        <header className="flex items-center justify-between gap-4 border-b border-rule px-5 py-2.5">
          <h2 className="truncate text-lg">{section.title}</h2>
          <div className="flex shrink-0 gap-2">
            <button className="btn" disabled={!dirty || busy} onClick={() => setText(section.text)}>
              Undo changes
            </button>
            <button className="btn btn-primary" disabled={!dirty || busy} onClick={() => saveEdit.mutate()}>
              {saveEdit.isPending ? "Saving…" : "Save edit"}
            </button>
          </div>
        </header>
        <CodeMirror
          value={text}
          onChange={setText}
          editable={!pending}
          extensions={[markdown(), EditorView.lineWrapping]}
          basicSetup={{ lineNumbers: false, foldGutter: false, highlightActiveLine: false }}
          className="font-[family-name:var(--font-prose)] text-[15px]"
          minHeight="18rem"
          maxHeight="32rem"
          aria-label={`Text of ${section.title}`}
        />
        {saveEdit.error && <ErrorNote error={saveEdit.error} title="Couldn't save the edit" />}
        {state?.edited && <p className="hint px-5 py-2">You edited this section. Score it again to see where it stands.</p>}
      </section>

      <div className="grid grid-cols-[minmax(0,1fr)_minmax(0,1fr)] gap-4">
        <section className="sheet px-5 py-4">
          <div className="mb-3 flex items-baseline justify-between gap-3">
            <h3 className="text-base">Scores</h3>
            <button className="btn" disabled={busy || dirty} onClick={() => evaluate.mutate()}>
              {evaluate.isPending ? "Scoring…" : "Score again"}
            </button>
          </div>
          <ScoreMarks scores={state?.scores ?? null} thresholds={thresholds} />
          {dirty && <p className="hint mt-2">Save your edit before scoring.</p>}
          {evaluate.error && <ErrorNote error={evaluate.error} title="Couldn't score the section" />}
          {state?.last_notes && <p className="mt-3">{state.last_notes}</p>}
        </section>

        <section className="sheet px-5 py-4">
          <h3 className="mb-2 text-base">Rewrite with your notes</h3>
          <label className="label sr-only" htmlFor="feedback">
            What should change
          </label>
          <textarea
            id="feedback"
            className="field min-h-24"
            placeholder="For example: open with the 1998 study, and cut the second paragraph."
            value={feedback}
            onChange={(e) => setFeedback(e.target.value)}
          />
          <div className="mt-2 flex items-center justify-between gap-3">
            <span className="hint">The current text is kept as a version.</span>
            <button
              className="btn btn-primary"
              disabled={busy || dirty || !feedback.trim()}
              onClick={() => revise.mutate()}
            >
              {revise.isPending ? "Rewriting…" : "Rewrite"}
            </button>
          </div>
          {revise.error && <ErrorNote error={revise.error} title="Couldn't rewrite the section" />}
        </section>
      </div>

      {state && (state.hallucination_flags.length > 0 || state.claims.length > 0) && (
        <section className="sheet px-5 py-4">
          {state.hallucination_flags.length > 0 && (
            <>
              <h3 className="mb-2 text-base">Flagged claims</h3>
              <ul className="mb-4 grid gap-2">
                {state.hallucination_flags.map((f, i) => (
                  <li key={i}>
                    <span className={SEVERITY_TONE[f.severity]}>{f.severity}: </span>
                    {f.claim}
                    {f.note && <span className="hint block">{f.note}</span>}
                  </li>
                ))}
              </ul>
            </>
          )}
          {state.claims.length > 0 && (
            <>
              <h3 className="mb-2 text-base">Claims and their sources</h3>
              <ul className="grid gap-2">
                {state.claims.map((c, i) => (
                  <li key={i}>
                    <span className={CLAIM_TONE[c.status]}>{c.status}</span>
                    {c.source_id ? <span className="hint"> ({c.source_id})</span> : null}: {c.claim}
                  </li>
                ))}
              </ul>
            </>
          )}
        </section>
      )}

      {section.versions.length > 0 && (
        <section className="sheet px-5 py-4">
          <h3 className="mb-2 text-base">Earlier versions</h3>
          <div className="mb-3 flex flex-wrap gap-2">
            {section.versions.map((v) => (
              <button
                key={v}
                className={`btn ${compare === v ? "!border-pencil !bg-pencil-soft" : ""}`}
                aria-pressed={compare === v}
                onClick={() => setCompare(compare === v ? null : v)}
              >
                Version {v}
              </button>
            ))}
          </div>
          {compare != null && <VersionDiff dir={dir} section={section.id} version={compare} current={section.text} />}
        </section>
      )}
    </div>
  );
}

function VersionDiff({
  dir,
  section,
  version,
  current,
}: {
  dir: string;
  section: string;
  version: number;
  current: string;
}) {
  const old = useQuery({
    queryKey: ["revision", dir, section, version],
    queryFn: () => commands.readRevision(dir, section, version),
  });
  const parts = useMemo(() => (old.data == null ? [] : diffWords(old.data, current)), [old.data, current]);
  if (old.error) return <ErrorNote error={old.error} title="Couldn't read that version" />;
  if (!old.data) return null;
  return (
    <div className="grid grid-cols-2 gap-4 font-[family-name:var(--font-prose)] text-[15px] leading-relaxed">
      <div>
        <p className="hint mb-1 font-[family-name:var(--font-ui)]">Version {version}</p>
        <div className="whitespace-pre-wrap rounded border border-rule bg-white p-3">
          {parts.map((p, i) =>
            p.added ? null : (
              <span key={i} className={p.removed ? "bg-mark-soft text-mark line-through" : ""}>
                {p.value}
              </span>
            ),
          )}
        </div>
      </div>
      <div>
        <p className="hint mb-1 font-[family-name:var(--font-ui)]">Now</p>
        <div className="whitespace-pre-wrap rounded border border-rule bg-white p-3">
          {parts.map((p, i) =>
            p.removed ? null : (
              <span key={i} className={p.added ? "bg-pencil-soft text-pencil" : ""}>
                {p.value}
              </span>
            ),
          )}
        </div>
      </div>
    </div>
  );
}
