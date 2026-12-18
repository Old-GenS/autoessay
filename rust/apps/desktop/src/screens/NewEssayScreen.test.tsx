import { beforeEach, describe, expect, it } from "vitest";
import { screen, waitFor } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { mockIPC } from "@tauri-apps/api/mocks";
import type { Problem, RunInput, RunPlan } from "../bindings";
import { renderWithQuery } from "../test/render";
import { useNav } from "../lib/nav";
import { useRun } from "../lib/runStore";
import { NewEssayScreen } from "./NewEssayScreen";

const styles = [
  {
    name: "magazine",
    use_case: "Long-form features",
    key_traits: [],
    thresholds: { accuracy: 8.5, coherence: 8.5, style: 8.5, source_integrity: 8.5 },
  },
];

function plan(input: RunInput): RunPlan {
  return {
    ...input,
    profile_use_case: "",
    project_dir: "C:/essays/x",
    stages: ["seed", "research", "outline", "sections", "assemble"],
    models: [],
    max_calls_per_section: 7,
  };
}

function backend(problems: (input: RunInput) => Problem[]) {
  const started: RunInput[] = [];
  mockIPC((cmd, args) => {
    const input = (args as { input?: RunInput } | undefined)?.input;
    switch (cmd) {
      case "list_styles":
        return styles;
      case "get_settings":
        return null;
      case "active_run":
        return null;
      case "plan_run":
        return input && plan(input);
      case "preflight":
        return input ? problems(input) : [];
      case "start_run":
        if (input) started.push(input);
        return { id: 1, kind: "run", project_dir: "C:/essays/x", section: null, started_unix: 0 };
      default:
        return null;
    }
  });
  return started;
}

describe("New essay", () => {
  beforeEach(() => {
    useRun.getState().reset();
    useNav.getState().go({ name: "new" });
  });

  it("lists what to fix and won't start until it's fixed", async () => {
    backend(() => [{ code: "missing_key", field: "key", message: "Add your OpenRouter API key." }]);
    const user = userEvent.setup();
    renderWithQuery(<NewEssayScreen />);
    await user.type(await screen.findByLabelText(/what should the essay be about/i), "Why cities plant trees");
    expect(await screen.findByText("Add your OpenRouter API key.")).toBeInTheDocument();
    expect(screen.getByRole("button", { name: "Start writing" })).toBeDisabled();
  });

  it("starts a run and moves to the progress screen", async () => {
    const started = backend((input) =>
      input.seed.trim() ? [] : [{ code: "empty_seed", field: "seed", message: "Write a topic first." }],
    );
    const user = userEvent.setup();
    renderWithQuery(<NewEssayScreen />);
    await user.type(await screen.findByLabelText(/what should the essay be about/i), "Why cities plant trees");
    const startButton = screen.getByRole("button", { name: "Start writing" });
    await waitFor(() => expect(startButton).toBeEnabled());
    await user.click(startButton);
    await waitFor(() => expect(useNav.getState().route).toEqual({ name: "run" }));
    expect(started[0]?.seed).toBe("Why cities plant trees");
    expect(useRun.getState().job?.id).toBe(1);
    expect(useRun.getState().order).toContain("sections");
  });
});
