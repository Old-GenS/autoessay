import { useState } from "react";
import { useMutation, useQuery, useQueryClient } from "@tanstack/react-query";
import { save } from "@tauri-apps/plugin-dialog";
import { revealItemInDir } from "@tauri-apps/plugin-opener";
import { commands, type ExportFormat, type ProjectDetail, type StyleMetrics } from "../bindings";
import { ErrorNote } from "../components/ErrorNote";
import { Markdown } from "../components/Markdown";
import { StatusBadge } from "../components/StatusBadge";
import { fmtScore } from "../lib/format";
import { revealLabel } from "../lib/platform";
import { useNav, type ProjectTab } from "../lib/nav";
import { SectionsTab } from "./SectionsTab";

const TABS: { id: ProjectTab; label: string }[] = [
  { id: "essay", label: "Essay" },
  { id: "sections", label: "Sections" },
  { id: "research", label: "Research and sources" },
  { id: "outline", label: "Outline" },
  { id: "panel", label: "Reader panel" },
];

export function ProjectScreen({ dir, tab = "essay" }: { dir: string; tab?: ProjectTab }) {
  const go = useNav((s) => s.go);
  const project = useQuery({ queryKey: ["project", dir], queryFn: () => commands.loadProject(dir) });
  const detail = project.data;

  return (
    <div className="mx-auto max-w-6xl px-8 py-7">
      {project.error && <ErrorNote error={project.error} title="Couldn't open this essay" />}
      {detail && (
        <>
          <header className="no-print mb-4 flex items-start justify-between gap-6">
            <div className="min-w-0">
              <h1 className="truncate text-2xl" title={detail.summary.title}>
                {detail.summary.title}
              </h1>
              <p className="hint mt-1 flex flex-wrap items-center gap-x-3 gap-y-1">
                <StatusBadge status={detail.summary.status} />
                <span>{detail.summary.style} style</span>
                <span>
                  {detail.summary.word_count ?? "–"} of {detail.summary.target_words} words
                </span>
                <span>Score {fmtScore(detail.summary.overall_score)}</span>
                <button className="btn-link" onClick={() => void revealItemInDir(dir)}>
                  {revealLabel()}
                </button>
              </p>
            </div>
            <ExportMenu dir={dir} essay={detail.essay_md} />
          </header>

          {detail.summary.status === "failed" && detail.state?.error && (
            <div className="no-print mb-4">
              <ErrorNote
                error={{ kind: "internal", message: detail.state.error }}
                title={
                  detail.state.failed_stage
                    ? `The run stopped at ${detail.state.failed_stage.replace("_", " ")}`
                    : "The run stopped"
                }
              />
            </div>
          )}

          <nav className="no-print mb-4 flex gap-1 border-b border-rule" role="tablist">
            {TABS.map((t) => (
              <button
                key={t.id}
                role="tab"
                aria-selected={tab === t.id}
                className={`-mb-px border-b-2 px-3 py-2 ${
                  tab === t.id ? "border-pencil font-semibold text-ink" : "border-transparent text-graphite hover:text-ink"
                }`}
                onClick={() => go({ name: "project", dir, tab: t.id })}
              >
                {t.label}
              </button>
            ))}
          </nav>

          {tab === "essay" && <EssayTab detail={detail} />}
          {tab === "sections" && <SectionsTab detail={detail} />}
          {tab === "research" && <ResearchTab detail={detail} />}
          {tab === "outline" && <OutlineTab detail={detail} />}
          {tab === "panel" && <PanelTab detail={detail} />}
        </>
      )}
    </div>
  );
}

function ExportMenu({ dir, essay }: { dir: string; essay: string | null }) {
  const [note, setNote] = useState<string | null>(null);
  const exportTo = useMutation({
    mutationFn: async (format: ExportFormat) => {
      const ext = format === "html" ? "html" : "md";
      const dest = await save({
        title: format === "html" ? "Save as web page" : "Save as Markdown",
        defaultPath: `essay.${ext}`,
        filters: [{ name: format === "html" ? "Web page" : "Markdown", extensions: [ext] }],
      });
      if (!dest) return null;
      return commands.exportEssay(dir, format, dest);
    },
    onSuccess: (path) => path && setNote(`Saved to ${path}`),
  });

  async function copy() {
    if (!essay) return;
    await navigator.clipboard.writeText(essay);
    setNote("Copied the essay as Markdown.");
  }

  const disabled = !essay;
  return (
    <div className="shrink-0 text-right">
      <div className="flex flex-wrap justify-end gap-2">
        <button className="btn" disabled={disabled} onClick={() => void copy()}>
          Copy Markdown
        </button>
        <button className="btn" disabled={disabled} onClick={() => exportTo.mutate("markdown")}>
          Save .md
        </button>
        <button className="btn" disabled={disabled} onClick={() => exportTo.mutate("html")}>
          Save .html
        </button>
        <button className="btn" disabled={disabled} onClick={() => window.print()}>
          Print or PDF
        </button>
      </div>
      {note && <p className="hint mt-1">{note}</p>}
      {exportTo.error && <ErrorNote error={exportTo.error} title="Couldn't save the essay" />}
    </div>
  );
}

function Metrics({ metrics }: { metrics: StyleMetrics }) {
  const rows: [string, string][] = [
    ["Words", String(metrics.words)],
    ["Sentences", String(metrics.sentences)],
    ["Average sentence", `${metrics.avg_sentence_length.toFixed(1)} words`],
    ["Reading ease", metrics.flesch_reading_ease.toFixed(0)],
    ["Passive voice", `${Math.round(metrics.passive_ratio * 100)}%`],
    ["Hedges", String(metrics.hedge_count)],
  ];
  return (
    <dl className="grid grid-cols-2 gap-x-4 gap-y-2">
      {rows.map(([k, v]) => (
        <div key={k}>
          <dt className="hint">{k}</dt>
          <dd className="tabular-nums">{v}</dd>
        </div>
      ))}
    </dl>
  );
}

function EssayTab({ detail }: { detail: ProjectDetail }) {
  if (!detail.essay_md) {
    return (
      <p className="sheet px-6 py-10 text-center">
        This essay hasn't been put together yet. Its sections are in the Sections tab.
      </p>
    );
  }
  return (
    <div className="grid grid-cols-[minmax(0,1fr)_14rem] gap-6">
      <article className="sheet print-only-essay px-10 py-8">
        <Markdown text={detail.essay_md} />
      </article>
      {detail.essay_metrics && (
        <aside className="no-print">
          <div className="sheet sticky top-4 px-4 py-4">
            <h2 className="mb-3 text-base">Measured</h2>
            <Metrics metrics={detail.essay_metrics} />
          </div>
        </aside>
      )}
    </div>
  );
}

function ResearchTab({ detail }: { detail: ProjectDetail }) {
  const sources = detail.sources.sources;
  const verified = sources.filter((s) => s.verified).length;
  return (
    <div className="grid gap-5">
      <section className="sheet px-6 py-5">
        <h2 className="mb-1 text-lg">Sources</h2>
        <p className="hint mb-3">
          {sources.length === 0
            ? "No sources were listed."
            : `${verified} of ${sources.length} found in Crossref or at their link.`}
        </p>
        <ol className="grid gap-3">
          {sources.map((s) => (
            <li key={s.id} className="grid grid-cols-[minmax(0,1fr)_auto] gap-3 border-t border-rule/60 pt-3">
              <div className="min-w-0">
                <p className="font-[family-name:var(--font-prose)] font-semibold">{s.title}</p>
                <p className="hint">
                  {[s.authors.join(", "), s.year, s.type].filter(Boolean).join(", ")}
                  {s.doi ? `, doi ${s.doi}` : ""}
                </p>
                {s.key_quote && <p className="mt-1 italic">“{s.key_quote}”</p>}
                {s.verification_detail && <p className="hint mt-1">{s.verification_detail}</p>}
              </div>
              <span
                className={`h-fit rounded px-2 py-0.5 text-xs font-semibold ${
                  s.verified ? "bg-pass-soft text-pass" : "bg-mark-soft text-mark"
                }`}
              >
                {s.verified ? "Found" : "Not found"}
              </span>
            </li>
          ))}
        </ol>
      </section>
      {detail.research_md && (
        <section className="sheet px-6 py-5">
          <h2 className="mb-3 text-lg">Research notes</h2>
          <Markdown text={detail.research_md} className="prose-essay prose-notes" />
        </section>
      )}
    </div>
  );
}

function OutlineTab({ detail }: { detail: ProjectDetail }) {
  const review = detail.outline_review;
  return (
    <div className="grid grid-cols-[minmax(0,1fr)_18rem] gap-6">
      <section className="sheet px-6 py-5">
        {detail.outline_md ? (
          <Markdown text={detail.outline_md} className="prose-essay prose-notes" />
        ) : (
          <p>No outline yet.</p>
        )}
      </section>
      <aside className="sheet h-fit px-4 py-4">
        <h2 className="mb-2 text-base">Outline review</h2>
        {review ? (
          <>
            <dl className="mb-3 grid grid-cols-2 gap-2">
              {(
                [
                  ["Thesis", review.thesis],
                  ["Structure", review.structure],
                  ["Sources", review.source_coverage],
                  ["Counterpoint", review.counterargument],
                ] as const
              ).map(([k, v]) => (
                <div key={k}>
                  <dt className="hint">{k}</dt>
                  <dd className="tabular-nums">{fmtScore(v)}</dd>
                </div>
              ))}
            </dl>
            {review.issues.length > 0 && (
              <ul className="ml-4 list-disc">
                {review.issues.map((issue, i) => (
                  <li key={i}>{issue}</li>
                ))}
              </ul>
            )}
            {review.notes && <p className="hint mt-2">{review.notes}</p>}
          </>
        ) : (
          <p className="hint">The outline wasn't reviewed.</p>
        )}
      </aside>
    </div>
  );
}

function PanelTab({ detail }: { detail: ProjectDetail }) {
  const dir = detail.summary.dir;
  const queryClient = useQueryClient();
  const active = useQuery({ queryKey: ["active"], queryFn: commands.activeRun });
  const busy = Boolean(active.data);
  const done = () => {
    void queryClient.invalidateQueries({ queryKey: ["project", dir] });
    void queryClient.invalidateQueries({ queryKey: ["active"] });
  };
  const panel = useMutation({ mutationFn: () => commands.runPanel(dir, () => {}), onSettled: done });
  const improve = useMutation({ mutationFn: () => commands.runImprove(dir, () => {}), onSettled: done });
  const pending = panel.isPending || improve.isPending;
  const noEssay = !detail.essay_md;

  return (
    <div className="grid gap-5">
      <section className="sheet px-6 py-5">
        <div className="mb-3 flex items-baseline justify-between gap-4">
          <div>
            <h2 className="text-lg">Reader panel</h2>
            <p className="hint">A domain expert, a general reader and an editor each react to the finished essay.</p>
          </div>
          <button className="btn" disabled={busy || pending || noEssay} onClick={() => panel.mutate()}>
            {panel.isPending ? "Reading…" : detail.panel_md ? "Ask again" : "Ask the panel"}
          </button>
        </div>
        {panel.error && <ErrorNote error={panel.error} />}
        {detail.panel_md && <Markdown text={detail.panel_md} className="prose-essay prose-notes" />}
      </section>
      <section className="sheet px-6 py-5">
        <div className="mb-3 flex items-baseline justify-between gap-4">
          <div>
            <h2 className="text-lg">Prompt improvements</h2>
            <p className="hint">Changes to the writing prompts, drawn from what the scores kept flagging in this essay. Nothing is changed for you.</p>
          </div>
          <button className="btn" disabled={busy || pending || noEssay} onClick={() => improve.mutate()}>
            {improve.isPending ? "Reading…" : detail.improvements_md ? "Suggest again" : "Suggest changes"}
          </button>
        </div>
        {improve.error && <ErrorNote error={improve.error} />}
        {detail.improvements_md && <Markdown text={detail.improvements_md} className="prose-essay prose-notes" />}
      </section>
      {noEssay && <p className="hint">Both need a finished essay.</p>}
      {busy && !pending && <p className="hint">Another job is running. These buttons come back when it ends.</p>}
    </div>
  );
}
