import { useMutation, useQuery, useQueryClient } from "@tanstack/react-query";
import { ask } from "@tauri-apps/plugin-dialog";
import { revealItemInDir } from "@tauri-apps/plugin-opener";
import { commands, type ProjectSummary } from "../bindings";
import { ErrorNote } from "../components/ErrorNote";
import { StatusBadge } from "../components/StatusBadge";
import { fmtAgo, fmtScore } from "../lib/format";
import { revealLabel } from "../lib/platform";
import { useNav } from "../lib/nav";

export function ProjectsScreen() {
  const go = useNav((s) => s.go);
  const queryClient = useQueryClient();
  const projects = useQuery({ queryKey: ["projects"], queryFn: commands.listProjects });
  const settings = useQuery({ queryKey: ["settings"], queryFn: commands.getSettings });

  const remove = useMutation({
    mutationFn: commands.deleteProject,
    onSuccess: () => queryClient.invalidateQueries({ queryKey: ["projects"] }),
  });

  async function confirmDelete(p: ProjectSummary) {
    const yes = await ask(`Delete “${p.title}” and every file in its folder? This can't be undone.`, {
      title: "Delete essay",
      kind: "warning",
      okLabel: "Delete",
      cancelLabel: "Keep it",
    });
    if (yes) remove.mutate(p.dir);
  }

  const rows = projects.data ?? [];

  return (
    <div className="mx-auto max-w-6xl px-8 py-7">
      <header className="mb-5 flex items-baseline justify-between gap-4">
        <div>
          <h1 className="text-2xl">Your essays</h1>
          {settings.data && <p className="hint mt-1">Saved in {settings.data.projects_root}</p>}
        </div>
        <button className="btn btn-primary" onClick={() => go({ name: "new" })}>
          New essay
        </button>
      </header>

      {projects.error && <ErrorNote error={projects.error} title="Couldn't read the projects folder" />}
      {remove.error && <ErrorNote error={remove.error} title="Couldn't delete the essay" />}

      {projects.isSuccess && rows.length === 0 && (
        <div className="sheet grid place-items-center gap-3 px-6 py-16 text-center">
          <p className="font-[family-name:var(--font-prose)] text-lg">No essays yet.</p>
          <p className="hint max-w-md">
            Give autoessay a topic and it researches, outlines, drafts each section, scores it and
            rewrites it until it passes.
          </p>
          <button className="btn btn-primary" onClick={() => go({ name: "new" })}>
            Write your first essay
          </button>
        </div>
      )}

      {rows.length > 0 && (
        <div className="sheet overflow-x-auto">
          <table className="w-full border-collapse text-left">
            <thead className="text-graphite">
              <tr className="border-b border-rule">
                <th className="px-4 py-2 font-medium">Essay</th>
                <th className="px-3 py-2 font-medium">Style</th>
                <th className="px-3 py-2 font-medium">Status</th>
                <th className="px-3 py-2 text-right font-medium">Score</th>
                <th className="px-3 py-2 text-right font-medium">Words</th>
                <th className="px-3 py-2 font-medium">Changed</th>
                <th className="px-4 py-2" />
              </tr>
            </thead>
            <tbody>
              {rows.map((p) => (
                <tr key={p.dir} className="border-b border-rule/60 last:border-0 hover:bg-desk/40">
                  <td className="w-full max-w-0 px-4 py-2.5">
                    <button
                      className="block w-full truncate text-left font-[family-name:var(--font-prose)] text-[15px] font-semibold hover:text-pencil"
                      onClick={() => go({ name: "project", dir: p.dir })}
                      title={p.dir}
                    >
                      {p.title}
                    </button>
                  </td>
                  <td className="whitespace-nowrap px-3 py-2.5">{p.style}</td>
                  <td className="whitespace-nowrap px-3 py-2.5">
                    <StatusBadge status={p.status} />
                    {p.failed_stage && <span className="hint ml-2">at {p.failed_stage.replace("_", " ")}</span>}
                  </td>
                  <td className="px-3 py-2.5 text-right tabular-nums">{fmtScore(p.overall_score)}</td>
                  <td className="whitespace-nowrap px-3 py-2.5 text-right tabular-nums">
                    {p.word_count ?? "–"}
                    <span className="hint"> / {p.target_words}</span>
                  </td>
                  <td className="px-3 py-2.5 whitespace-nowrap">{fmtAgo(p.updated_unix)}</td>
                  <td className="px-4 py-2.5">
                    <div className="flex justify-end gap-3 whitespace-nowrap">
                      <button className="btn-link" onClick={() => void revealItemInDir(p.dir)}>
                        {revealLabel()}
                      </button>
                      <button
                        className="btn-link"
                        onClick={() =>
                          go({ name: "new", prefill: { profile: p.style, target_words: p.target_words } })
                        }
                      >
                        Reuse settings
                      </button>
                      <button className="btn-link !text-mark" onClick={() => void confirmDelete(p)}>
                        Delete
                      </button>
                    </div>
                  </td>
                </tr>
              ))}
            </tbody>
          </table>
        </div>
      )}
    </div>
  );
}
