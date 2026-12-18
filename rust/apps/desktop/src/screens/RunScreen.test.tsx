import { beforeEach, describe, expect, it } from "vitest";
import { act, screen } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { mockIPC } from "@tauri-apps/api/mocks";
import { renderWithQuery } from "../test/render";
import { useRun } from "../lib/runStore";
import { useNav } from "../lib/nav";
import { RunScreen } from "./RunScreen";

const input = {
  seed: "Why cities plant trees",
  notes: null,
  profile: "magazine",
  audience: 3,
  target_words: 1500,
  max_cycles: 3,
  verify_sources: true,
  outline_review: true,
  double_judge: false,
};

describe("Run screen", () => {
  beforeEach(() => useRun.getState().reset());

  it("shows progress and stops the run when asked", async () => {
    const cancelled: unknown[] = [];
    mockIPC((cmd, args) => {
      if (cmd === "list_styles") return [];
      if (cmd === "cancel_run") {
        cancelled.push(args);
        return true;
      }
      return null;
    });
    const run = useRun.getState();
    run.begin(input, ["seed", "outline", "sections"]);
    run.setJob({ id: 7, kind: "run", project_dir: "C:/essays/trees", section: null, started_unix: 0 });
    run.apply({ type: "outline_ready", sections: ["Shade", "Cost"], review_passed: true });
    run.apply({ type: "section_started", id: "sec_01", title: "Shade", index: 1, total: 2 });

    const user = userEvent.setup();
    renderWithQuery(<RunScreen />);
    expect(screen.getByRole("heading", { name: "Why cities plant trees" })).toBeInTheDocument();
    expect(screen.getByText("Drafting")).toBeInTheDocument();

    await user.click(screen.getByRole("button", { name: "Stop writing" }));
    expect(cancelled).toEqual([{ id: 7 }]);

    act(() => useRun.getState().apply({ type: "cancelled", stage: "sections" }));
    expect(screen.getByText(/You stopped this run/)).toBeInTheDocument();
    await user.click(screen.getByRole("button", { name: "Open the essay" }));
    expect(useNav.getState().route).toEqual({ name: "project", dir: "C:/essays/trees" });
  });

  it("explains a failure", () => {
    mockIPC(() => []);
    const run = useRun.getState();
    run.begin(input, ["seed", "research"]);
    run.apply({ type: "stage_started", stage: "research" });
    run.apply({ type: "failed", stage: "research", message: "OpenRouter is busy. Try again in a minute." });
    renderWithQuery(<RunScreen />);
    expect(screen.getByRole("alert")).toHaveTextContent("Stopped at Research");
    expect(screen.getByRole("alert")).toHaveTextContent("OpenRouter is busy");
  });
});
