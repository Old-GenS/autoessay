# autoessay desktop app

A Windows app for the autoessay pipeline: type a topic, watch each section get
drafted, scored and rewritten, then read, edit and export the essay. It runs the
same Rust pipeline as the CLI (`autoessay-pipeline`) inside a Tauri 2 window.

## Run it on Windows

You need:

- [Rust](https://rustup.rs) (stable, with the MSVC toolchain rustup offers by default)
- [Node.js](https://nodejs.org) 22 or newer
- Microsoft C++ Build Tools ("Desktop development with C++"), which rustup asks for
- WebView2, which Windows 10 and 11 already include

Then, from this folder:

```powershell
npm ci
npm run tauri dev       # opens the app with live reload
npm run tauri build     # makes the installer in ..\..\target\release\bundle\nsis\
```

On first launch the app opens Settings. Paste an OpenRouter key and press
**Save key**, or tick **Demo mode** to try every screen with built-in sample text
and no network calls.

## Where things live

- **API key:** Windows Credential Manager, under `autoessay` / `openrouter`. No
  command hands it back to the window; the app only reports where a key came
  from. If none is saved there, it falls back to `OPENROUTER_API_KEY` in the
  environment, then to a `.env` file, the same as the CLI.
- **Settings:** `%APPDATA%\com.autoessay.desktop\settings.json` (models, Crossref
  email, essays folder, run defaults, demo mode). No secrets.
- **Essays:** `Documents\autoessay\<first words of the topic>\` by default, in the same
  layout the CLI writes, so either tool can open the other's projects.

## Develop

```sh
npm run typecheck && npm run lint && npm test   # front end
cargo test -p autoessay-desktop                 # Rust side, from rust/
```

`src/bindings.ts` holds the TypeScript types and calls for the Rust commands in
`src-tauri/src/commands.rs`. They're written by hand for now (tauri-specta, which
would generate them, is still a release candidate), so change both together.
Each command also needs its `allow-…` permission in
`src-tauri/capabilities/default.json`.

On Linux the app builds and runs for development (install
`libwebkit2gtk-4.1-dev` and friends), but only Windows is supported for now.

## Release

Push a tag like `app-v0.1.0`. The **Release desktop app** workflow builds the NSIS
installer on Windows and attaches it to a draft GitHub release. The installer
isn't code-signed yet, so SmartScreen will warn on first run.
