import { useQuery } from "@tanstack/react-query";
import { commands } from "../bindings";
import { useNav, type Route } from "../lib/nav";
import { useRun } from "../lib/runStore";

const ITEMS: { label: string; route: Route }[] = [
  { label: "Projects", route: { name: "projects" } },
  { label: "New essay", route: { name: "new" } },
  { label: "Settings", route: { name: "settings" } },
];

export function Sidebar() {
  const route = useNav((s) => s.route);
  const go = useNav((s) => s.go);
  const outcome = useRun((s) => s.outcome);
  const active = useQuery({ queryKey: ["active"], queryFn: commands.activeRun, refetchInterval: 5000 });
  const demo = useQuery({ queryKey: ["settings"], queryFn: commands.getSettings }).data?.settings.demo_mode;
  const running = outcome === "running" || active.data?.kind === "run";

  return (
    <nav className="no-print flex w-52 shrink-0 flex-col border-r border-rule bg-sheet px-3 py-4" aria-label="Main">
      <p className="mb-6 px-2 font-[family-name:var(--font-prose)] text-xl font-semibold">autoessay</p>
      <ul className="grid gap-0.5">
        {ITEMS.map((item) => {
          const current =
            route.name === item.route.name || (item.route.name === "projects" && route.name === "project");
          return (
            <li key={item.label}>
              <button
                onClick={() => go(item.route)}
                aria-current={current ? "page" : undefined}
                className={`w-full rounded-md px-2 py-1.5 text-left ${
                  current ? "bg-pencil-soft font-semibold text-pencil" : "hover:bg-desk"
                }`}
              >
                {item.label}
              </button>
            </li>
          );
        })}
      </ul>
      {running && (
        <button
          onClick={() => go({ name: "run" })}
          className="mt-6 flex items-center gap-2 rounded-md border border-pencil/40 px-2 py-1.5 text-left text-pencil"
        >
          <span className="h-2 w-2 animate-pulse rounded-full bg-pencil" aria-hidden />
          Writing an essay
        </button>
      )}
      <div className="mt-auto px-2">
        {demo && (
          <p className="hint">
            Demo mode is on. Runs use a built-in sample model, not OpenRouter.
          </p>
        )}
      </div>
    </nav>
  );
}
