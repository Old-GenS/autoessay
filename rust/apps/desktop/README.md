# autoessay desktop app

A desktop app for the autoessay pipeline: type a topic, watch each section get
drafted, scored and rewritten, then read, edit and export the essay. It runs the
same Rust pipeline as the CLI (`autoessay-pipeline`) inside a Tauri 2 window, on
Windows, macOS and Linux (including a Steam Deck in desktop mode).

## Get a build

Every pull request that touches `rust/` runs the **Desktop builds** workflow.
Open the run from the pull request's Checks tab (or the Actions tab), scroll to
**Artifacts**, and download the one you need. GitHub wraps each in a zip.

| Artifact | What's inside |
| --- | --- |
| `autoessay-windows-installer` | `autoessay_<version>_x64-setup.exe` |
| `autoessay-mac-apple-silicon` | `autoessay_<version>_aarch64.dmg` |
| `autoessay-linux-appimage` | `autoessay_<version>_amd64.AppImage` |

None of them are signed by a paid certificate yet, so each system asks once
before the first run:

- **Windows:** SmartScreen says it protected your PC. Choose **More info**, then
  **Run anyway**.
- **Mac:** open the dmg and drag autoessay to Applications. Open it once; macOS
  says it can't check it. Then go to System Settings > Privacy & Security, scroll
  down, choose **Open Anyway** next to autoessay, and confirm. If macOS ever says
  the app is damaged, run `xattr -dr com.apple.quarantine /Applications/autoessay.app`
  in Terminal and open it again.
- **Steam Deck:** switch to desktop mode, unzip the download, right-click the
  AppImage, choose Properties > Permissions, tick **Is executable**, then
  double-click it. (Or `chmod +x autoessay_*.AppImage` in Konsole.)

On first launch the app opens Settings. Paste an OpenRouter key and press
**Save key**, or tick **Demo mode** to try every screen with built-in sample text
and no network calls.

## Build it yourself

You need [Rust](https://rustup.rs) (stable) and [Node.js](https://nodejs.org) 22
or newer, plus:

- **Windows:** Microsoft C++ Build Tools ("Desktop development with C++"), which
  rustup asks for. WebView2 ships with Windows 10 and 11.
- **macOS:** Xcode Command Line Tools (`xcode-select --install`).
- **Linux:** `libwebkit2gtk-4.1-dev libgtk-3-dev librsvg2-dev
  libayatana-appindicator3-dev libssl-dev patchelf` (Debian/Ubuntu names).

Then, from this folder:

```sh
npm ci
npm run tauri dev                           # opens the app with live reload
npm run tauri build -- --bundles nsis       # Windows installer
npm run tauri build -- --bundles app,dmg    # Mac app and dmg
npm run tauri build -- --bundles appimage   # Linux AppImage
```

Builds land in `../../target/release/bundle/`.

## Where things live

- **API key:** the system's own key store, under `autoessay` / `openrouter`:
  Windows Credential Manager, the macOS Keychain, or the Secret Service keyring
  on Linux (GNOME Keyring or KDE Wallet). No command hands it back to the window;
  the app only reports where a key came from. If none is saved there, it falls
  back to `OPENROUTER_API_KEY` in the environment, then to a `.env` file in the
  settings folder below, then to `.env` in the folder the app started from.
- **No keyring?** Some Linux setups, a Steam Deck among them, may have no keyring
  the app can reach. Settings then says so and shows the `.env` path to use,
  usually `~/.config/com.autoessay.desktop/.env`, with one line:
  `OPENROUTER_API_KEY=your-key`.
- **Settings:** `settings.json` in `%APPDATA%\com.autoessay.desktop\` on Windows,
  `~/Library/Application Support/com.autoessay.desktop/` on a Mac, and
  `~/.config/com.autoessay.desktop/` on Linux (models, Crossref email, essays
  folder, run defaults, demo mode). No secrets.
- **Essays:** `Documents/autoessay/<first words of the topic>/` by default, in the
  same layout the CLI writes, so either tool can open the other's projects.

On a Mac, a newer unsigned build may ask once to use the key saved by an older
one. Choose **Always Allow**.

On Linux, if the window opens blank, start it with
`WEBKIT_DISABLE_DMABUF_RENDERER=1` set.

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

## Release

Push a tag like `app-v0.1.0`. The **Release desktop app** workflow builds the NSIS
installer on Windows and attaches it to a draft GitHub release. For Mac and Linux
builds, use the **Desktop builds** artifacts above for now.
