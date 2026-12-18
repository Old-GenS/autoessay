import { useState } from "react";
import { useMutation, useQuery, useQueryClient } from "@tanstack/react-query";
import { open } from "@tauri-apps/plugin-dialog";
import { commands, type KeySource, type KeyTest, type Settings, type SettingsView } from "../bindings";
import { ErrorNote } from "../components/ErrorNote";
import { AUDIENCE_LABELS } from "../lib/format";

function sourceText(source: KeySource, storeName: string): string {
  switch (source) {
    case "credential_manager":
      return `Saved in ${storeName}.`;
    case "environment":
      return "Read from the OPENROUTER_API_KEY environment variable.";
    case "dot_env":
      return "Read from a .env file.";
    case "none":
      return "No key yet.";
  }
}

function testMessage(result: KeyTest): { text: string; good: boolean } {
  switch (result.outcome) {
    case "accepted":
      return { text: "OpenRouter accepted the key.", good: true };
    case "rejected":
      return { text: "OpenRouter turned the key down. Check it and save it again.", good: false };
    case "unreachable":
      return { text: `Couldn't reach OpenRouter: ${result.message}`, good: false };
    case "no_key":
      return { text: "There's no key to test.", good: false };
  }
}

export function SettingsScreen({ firstRun = false }: { firstRun?: boolean }) {
  return (
    <div className="mx-auto grid max-w-3xl gap-5 px-8 py-7">
      <header>
        <h1 className="text-2xl">Settings</h1>
        {firstRun && (
          <p className="mt-2">
            autoessay writes with models on OpenRouter. Add your API key to start, or turn on demo mode to try the app
            with made-up text.
          </p>
        )}
      </header>
      <KeySection />
      <PreferencesSection />
    </div>
  );
}

function KeySection() {
  const queryClient = useQueryClient();
  const status = useQuery({ queryKey: ["key"], queryFn: commands.hasApiKey });
  const [draft, setDraft] = useState("");
  const [replacing, setReplacing] = useState(false);
  const [tested, setTested] = useState<KeyTest | null>(null);

  const changed = () => {
    setTested(null);
    void queryClient.invalidateQueries({ queryKey: ["key"] });
    void queryClient.invalidateQueries({ queryKey: ["preflight"] });
  };
  const saveKey = useMutation({
    mutationFn: () => commands.setApiKey(draft.trim()),
    onSuccess: () => {
      setDraft("");
      setReplacing(false);
      changed();
    },
  });
  const removeKey = useMutation({ mutationFn: commands.deleteApiKey, onSuccess: changed });
  const testKey = useMutation({ mutationFn: commands.testApiKey, onSuccess: setTested });

  const s = status.data;
  const showForm = !s?.present || replacing;
  const result = tested ? testMessage(tested) : null;

  return (
    <section className="sheet px-6 py-5">
      <h2 className="mb-1 text-lg">OpenRouter API key</h2>
      <p className="hint mb-3">
        The key stays on this computer. The app sends it only to OpenRouter, and never shows it again after you save it.
      </p>
      {status.error && <ErrorNote error={status.error} />}
      {s && (
        <p className="mb-3">
          {sourceText(s.source, s.store_name)}
          {s.store_error && s.present && <span className="hint block">Key store: {s.store_error}</span>}
        </p>
      )}
      {s?.store_error && !s.present && (
        <div className="mb-3 rounded-md border border-rule bg-desk/50 px-3 py-2">
          <p>
            This computer has no keyring the app can use, so it can't save the key itself. Put this line
            in {s.env_file ? <code className="break-all">{s.env_file}</code> : "a .env file next to the app"},
            then reopen the app:
          </p>
          <pre className="mt-1 select-all">OPENROUTER_API_KEY=your-key</pre>
          <p className="hint mt-1">Or turn on demo mode below to try the app without a key.</p>
        </div>
      )}

      {showForm ? (
        <form
          className="flex gap-2"
          onSubmit={(e) => {
            e.preventDefault();
            if (draft.trim()) saveKey.mutate();
          }}
        >
          <label htmlFor="api-key" className="sr-only">
            API key
          </label>
          <input
            id="api-key"
            type="password"
            autoComplete="off"
            spellCheck={false}
            className="field font-mono"
            placeholder="sk-or-…"
            value={draft}
            onChange={(e) => setDraft(e.target.value)}
          />
          <button className="btn btn-primary shrink-0 whitespace-nowrap" type="submit" disabled={!draft.trim() || saveKey.isPending}>
            Save key
          </button>
          {replacing && (
            <button className="btn" type="button" onClick={() => setReplacing(false)}>
              Cancel
            </button>
          )}
        </form>
      ) : (
        <div className="flex flex-wrap gap-2">
          <button className="btn" disabled={testKey.isPending} onClick={() => testKey.mutate()}>
            {testKey.isPending ? "Testing…" : "Test key"}
          </button>
          <button className="btn" onClick={() => setReplacing(true)}>
            Replace key
          </button>
          {s?.source === "credential_manager" && (
            <button className="btn btn-danger" disabled={removeKey.isPending} onClick={() => removeKey.mutate()}>
              Remove key
            </button>
          )}
        </div>
      )}
      {result && (
        <p role="status" className={`mt-2 ${result.good ? "text-pass" : "text-mark"}`}>
          {result.text}
        </p>
      )}
      {saveKey.error && <ErrorNote error={saveKey.error} title="Couldn't save the key" />}
      {removeKey.error && <ErrorNote error={removeKey.error} title="Couldn't remove the key" />}
      {testKey.error && <ErrorNote error={testKey.error} title="Couldn't test the key" />}
    </section>
  );
}

function PreferencesSection() {
  const view = useQuery({ queryKey: ["settings"], queryFn: commands.getSettings });
  if (view.error) return <ErrorNote error={view.error} title="Couldn't read the settings" />;
  if (!view.data) return null;
  return <PreferencesForm view={view.data} />;
}

function PreferencesForm({ view }: { view: SettingsView }) {
  const queryClient = useQueryClient();
  const styles = useQuery({ queryKey: ["styles"], queryFn: commands.listStyles });
  const [form, setForm] = useState<Settings>(view.settings);
  const [saved, setSaved] = useState(false);

  const saveSettings = useMutation({
    mutationFn: (settings: Settings) => commands.saveSettings(settings),
    onSuccess: (next) => {
      queryClient.setQueryData(["settings"], next);
      void queryClient.invalidateQueries({ queryKey: ["projects"] });
      void queryClient.invalidateQueries({ queryKey: ["preflight"] });
      setForm(next.settings);
      setSaved(true);
    },
  });

  const set = (patch: Partial<Settings>) => {
    setSaved(false);
    setForm({ ...form, ...patch });
  };
  const setDefault = (patch: Partial<Settings["defaults"]>) => set({ defaults: { ...form.defaults, ...patch } });
  const models = view.default_models;
  const text = (v: string) => (v.trim() ? v : null);

  async function pickFolder() {
    const picked = await open({ directory: true, title: "Folder for your essays" });
    if (typeof picked === "string") set({ projects_dir: picked });
  }

  return (
    <form
      className="grid gap-5"
      onSubmit={(e) => {
        e.preventDefault();
        saveSettings.mutate(form);
      }}
    >
      <section className="sheet grid gap-4 px-6 py-5">
        <div>
          <h2 className="text-lg">Demo mode</h2>
          <label className="mt-2 flex items-start gap-2">
            <input
              type="checkbox"
              className="mt-1"
              checked={form.demo_mode}
              onChange={(e) => set({ demo_mode: e.target.checked })}
            />
            <span>
              Write with made-up text instead of calling OpenRouter. Nothing is sent anywhere and nothing costs money.
            </span>
          </label>
        </div>
      </section>

      <section className="sheet grid gap-4 px-6 py-5">
        <div>
          <h2 className="text-lg">Models</h2>
          <p className="hint">OpenRouter model ids. Leave a box empty to use the one shown in it.</p>
        </div>
        {(
          [
            ["writer_model", "Writer", "Drafts and rewrites the sections.", models.writer],
            ["editor_model", "Editor", "Scores each section. Must differ from the writer.", models.editor],
            ["judge_model", "Second judge", "Used only when a run asks for two judges.", models.judge],
          ] as const
        ).map(([key, label, hint, fallback]) => (
          <div key={key}>
            <label className="label" htmlFor={key}>
              {label}
            </label>
            <input
              id={key}
              className="field"
              spellCheck={false}
              placeholder={fallback ?? "Not set"}
              value={form[key] ?? ""}
              onChange={(e) => set({ [key]: text(e.target.value) })}
            />
            <p className="hint mt-1">{hint}</p>
          </div>
        ))}
        <div>
          <label className="label" htmlFor="crossref_email">
            Email for Crossref
          </label>
          <input
            id="crossref_email"
            type="email"
            className="field"
            value={form.crossref_email ?? ""}
            onChange={(e) => set({ crossref_email: text(e.target.value) })}
          />
          <p className="hint mt-1">
            Optional. Crossref answers source checks faster when it knows who is asking.
          </p>
        </div>
      </section>

      <section className="sheet grid gap-4 px-6 py-5">
        <h2 className="text-lg">Where essays are saved</h2>
        <div className="flex items-center gap-2">
          <input
            aria-label="Essays folder"
            className="field"
            placeholder={view.default_projects_dir}
            value={form.projects_dir ?? ""}
            onChange={(e) => set({ projects_dir: text(e.target.value) })}
          />
          <button type="button" className="btn shrink-0" onClick={() => void pickFolder()}>
            Choose…
          </button>
        </div>
      </section>

      <section className="sheet grid grid-cols-2 gap-4 px-6 py-5">
        <h2 className="col-span-2 text-lg">New essays start with</h2>
        <div>
          <label className="label" htmlFor="d-profile">
            Style
          </label>
          <select
            id="d-profile"
            className="field"
            value={form.defaults.profile}
            onChange={(e) => setDefault({ profile: e.target.value })}
          >
            {(styles.data ?? [{ name: form.defaults.profile }]).map((s) => (
              <option key={s.name} value={s.name}>
                {s.name}
              </option>
            ))}
          </select>
        </div>
        <div>
          <label className="label" htmlFor="d-audience">
            Reader
          </label>
          <select
            id="d-audience"
            className="field"
            value={form.defaults.audience}
            onChange={(e) => setDefault({ audience: Number(e.target.value) })}
          >
            {AUDIENCE_LABELS.map((label, i) => (
              <option key={label} value={i + 1}>
                {label}
              </option>
            ))}
          </select>
        </div>
        <div>
          <label className="label" htmlFor="d-words">
            Words
          </label>
          <input
            id="d-words"
            type="number"
            className="field"
            min={300}
            step={100}
            value={form.defaults.target_words}
            onChange={(e) => setDefault({ target_words: Number(e.target.value) })}
          />
        </div>
        <div>
          <label className="label" htmlFor="d-cycles">
            Rewrites per section, at most
          </label>
          <input
            id="d-cycles"
            type="number"
            className="field"
            min={1}
            value={form.defaults.max_cycles}
            onChange={(e) => setDefault({ max_cycles: Number(e.target.value) })}
          />
        </div>
        {(
          [
            ["verify_sources", "Check sources in Crossref"],
            ["outline_review", "Review the outline before writing"],
            ["double_judge", "Score with two judges"],
          ] as const
        ).map(([key, label]) => (
          <label key={key} className="col-span-2 flex items-center gap-2">
            <input
              type="checkbox"
              checked={form.defaults[key]}
              onChange={(e) => setDefault({ [key]: e.target.checked })}
            />
            {label}
          </label>
        ))}
      </section>

      {saveSettings.error && <ErrorNote error={saveSettings.error} title="Couldn't save the settings" />}
      <div className="flex items-center justify-end gap-3">
        {saved && (
          <span role="status" className="text-pass">
            Saved.
          </span>
        )}
        <button className="btn btn-primary" type="submit" disabled={saveSettings.isPending}>
          Save settings
        </button>
      </div>
    </form>
  );
}
