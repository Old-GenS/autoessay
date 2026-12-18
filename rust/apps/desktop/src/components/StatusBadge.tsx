import type { ProjectStatus } from "../bindings";

const STYLE: Record<ProjectStatus, string> = {
  complete: "bg-pass-soft text-pass",
  running: "bg-pencil-soft text-pencil",
  cancelled: "bg-desk text-graphite",
  failed: "bg-mark-soft text-mark",
  incomplete: "bg-desk text-graphite",
};

const LABEL: Record<ProjectStatus, string> = {
  complete: "Complete",
  running: "Writing",
  cancelled: "Stopped",
  failed: "Failed",
  incomplete: "Unfinished",
};

export function StatusBadge({ status }: { status: ProjectStatus }) {
  return (
    <span className={`inline-block rounded px-2 py-0.5 text-xs font-semibold ${STYLE[status]}`}>
      {LABEL[status]}
    </span>
  );
}
