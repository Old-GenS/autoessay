import { useEffect } from "react";
import { useQuery, useQueryClient } from "@tanstack/react-query";
import { listen } from "@tauri-apps/api/event";
import { ask } from "@tauri-apps/plugin-dialog";
import { commands, type RunStatusEvent } from "./bindings";
import { useNav } from "./lib/nav";
import { useRun } from "./lib/runStore";
import { Sidebar } from "./components/Sidebar";
import { ProjectsScreen } from "./screens/ProjectsScreen";
import { NewEssayScreen } from "./screens/NewEssayScreen";
import { RunScreen } from "./screens/RunScreen";
import { ProjectScreen } from "./screens/ProjectScreen";
import { SettingsScreen } from "./screens/SettingsScreen";

export function App() {
  const route = useNav((s) => s.route);
  const go = useNav((s) => s.go);
  const queryClient = useQueryClient();

  // First launch with no key (and no demo mode) opens Settings.
  const key = useQuery({ queryKey: ["key"], queryFn: commands.hasApiKey });
  const settings = useQuery({ queryKey: ["settings"], queryFn: commands.getSettings });
  const needsKey = key.data && settings.data && !key.data.present && !settings.data.settings.demo_mode;
  useEffect(() => {
    if (needsKey) go({ name: "settings" });
  }, [needsKey, go]);

  // Jobs start and end: refresh the project list and the sidebar.
  useEffect(() => {
    const unlisten = listen<RunStatusEvent>("run-status", () => {
      void queryClient.invalidateQueries({ queryKey: ["active"] });
      void queryClient.invalidateQueries({ queryKey: ["projects"] });
    });
    return () => {
      void unlisten.then((f) => f());
    };
  }, [queryClient]);

  // Closing the window while a job runs asks first.
  useEffect(() => {
    const unlisten = listen("close-requested", async () => {
      const yes = await ask(
        "An essay is still being written. Close anyway? The run stops and the files written so far are kept.",
        { title: "Close autoessay", kind: "warning", okLabel: "Stop and close", cancelLabel: "Keep writing" },
      );
      if (yes) await commands.confirmQuit();
    });
    return () => {
      void unlisten.then((f) => f());
    };
  }, []);

  return (
    <div className="flex h-full">
      <Sidebar />
      <main className="min-w-0 flex-1 overflow-y-auto">
        {route.name === "projects" && <ProjectsScreen />}
        {route.name === "new" && <NewEssayScreen prefill={route.prefill} />}
        {route.name === "run" && <RunScreen />}
        {route.name === "project" && <ProjectScreen dir={route.dir} tab={route.tab} />}
        {route.name === "settings" && <SettingsScreen firstRun={Boolean(needsKey)} />}
      </main>
      <RunWatcher />
    </div>
  );
}

/** Keeps the run store's job in step with the app-wide status. */
function RunWatcher() {
  const outcome = useRun((s) => s.outcome);
  const queryClient = useQueryClient();
  useEffect(() => {
    if (outcome && outcome !== "running") {
      void queryClient.invalidateQueries({ queryKey: ["projects"] });
    }
  }, [outcome, queryClient]);
  return null;
}
