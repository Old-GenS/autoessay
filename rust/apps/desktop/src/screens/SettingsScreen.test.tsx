import { describe, expect, it } from "vitest";
import { screen, waitFor } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { mockIPC } from "@tauri-apps/api/mocks";
import type { KeyStatus, SettingsView } from "../bindings";
import { renderWithQuery } from "../test/render";
import { SettingsScreen } from "./SettingsScreen";

const view: SettingsView = {
  settings: {
    projects_dir: null,
    writer_model: null,
    editor_model: null,
    judge_model: null,
    crossref_email: null,
    defaults: {
      profile: "magazine",
      audience: 3,
      target_words: 1500,
      max_cycles: 3,
      verify_sources: true,
      outline_review: true,
      double_judge: false,
    },
    demo_mode: false,
  },
  default_models: { writer: "writer/model", editor: "editor/model", judge: null },
  default_projects_dir: "C:/Users/sz/Documents/autoessay",
  projects_root: "C:/Users/sz/Documents/autoessay",
};

function status(patch: Partial<KeyStatus>): KeyStatus {
  return {
    present: false,
    source: "none",
    store_error: null,
    store_name: "the macOS Keychain",
    env_file: "/home/deck/.config/com.autoessay.desktop/.env",
    ...patch,
  };
}

function backend(initial: KeyStatus) {
  let key = initial;
  const calls: { cmd: string; args: unknown }[] = [];
  mockIPC((cmd, args) => {
    calls.push({ cmd, args });
    switch (cmd) {
      case "has_api_key":
        return key;
      case "set_api_key":
        key = { ...key, present: true, source: "credential_manager", store_error: null };
        return key;
      case "test_api_key":
        return { outcome: "rejected" };
      case "get_settings":
        return view;
      case "list_styles":
        return [];
      case "save_settings":
        return { ...view, settings: (args as { settings: SettingsView["settings"] }).settings };
      default:
        return null;
    }
  });
  return calls;
}

describe("Settings", () => {
  it("saves a key and never shows it again", async () => {
    const calls = backend(status({}));
    const user = userEvent.setup();
    renderWithQuery(<SettingsScreen firstRun />);

    const field = await screen.findByLabelText("API key");
    expect(field).toHaveAttribute("type", "password");
    await user.type(field, "sk-or-secret");
    await user.click(screen.getByRole("button", { name: "Save key" }));

    expect(await screen.findByText("Saved in the macOS Keychain.")).toBeInTheDocument();
    expect(calls.find((c) => c.cmd === "set_api_key")?.args).toEqual({ key: "sk-or-secret" });
    expect(screen.queryByDisplayValue("sk-or-secret")).toBeNull();
    expect(screen.queryByLabelText("API key")).toBeNull();
  });

  it("explains the .env file when there's no keyring", async () => {
    backend(status({ store_error: "No default store has been set" }));
    renderWithQuery(<SettingsScreen firstRun />);
    expect(await screen.findByText("/home/deck/.config/com.autoessay.desktop/.env")).toBeInTheDocument();
    expect(screen.getByText("OPENROUTER_API_KEY=your-key")).toBeInTheDocument();
  });

  it("says when OpenRouter turns the key down", async () => {
    backend(status({ present: true, source: "environment" }));
    const user = userEvent.setup();
    renderWithQuery(<SettingsScreen />);
    await user.click(await screen.findByRole("button", { name: "Test key" }));
    expect(await screen.findByRole("status")).toHaveTextContent("turned the key down");
    // A key from the environment can't be removed from the app.
    expect(screen.queryByRole("button", { name: "Remove key" })).toBeNull();
  });

  it("saves the models it was given", async () => {
    const calls = backend(status({ present: true, source: "credential_manager" }));
    const user = userEvent.setup();
    renderWithQuery(<SettingsScreen />);
    const writer = await screen.findByLabelText("Writer");
    expect(writer).toHaveAttribute("placeholder", "writer/model");
    await user.type(writer, "my/writer");
    await user.click(screen.getByRole("button", { name: "Save settings" }));
    await waitFor(() => expect(calls.some((c) => c.cmd === "save_settings")).toBe(true));
    const saved = calls.find((c) => c.cmd === "save_settings")?.args as { settings: SettingsView["settings"] };
    expect(saved.settings.writer_model).toBe("my/writer");
    expect(saved.settings.editor_model).toBeNull();
  });
});
