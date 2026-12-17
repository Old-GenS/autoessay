import { toAppError } from "../bindings";
import { useNav } from "../lib/nav";

/** A failed command, in plain words, with the way to fix it when there is one. */
export function ErrorNote({ error, title }: { error: unknown; title?: string }) {
  const go = useNav((s) => s.go);
  const e = toAppError(error);
  if (e.kind === "cancelled") return null;
  const keyProblem = e.kind === "missing_key" || e.kind === "key_rejected";
  return (
    <div role="alert" className="rounded-md border border-mark/40 bg-mark-soft px-3 py-2 text-ink">
      {title && <p className="font-semibold">{title}</p>}
      <p>
        {e.kind === "missing_key" ? "Add your OpenRouter API key in Settings to start." : e.message}
        {e.kind === "io" && e.path ? ` (${e.path})` : ""}
      </p>
      {keyProblem && (
        <button className="btn-link mt-1" onClick={() => go({ name: "settings" })}>
          Open Settings
        </button>
      )}
    </div>
  );
}
