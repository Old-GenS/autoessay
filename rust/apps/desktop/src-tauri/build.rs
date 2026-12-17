//! Tauri build script. Listing the app's commands here makes Tauri generate an
//! `allow-<command>` permission for each, and only commands granted in
//! `capabilities/default.json` can be called from the window.

const COMMANDS: &[&str] = &[
    "list_styles",
    "plan_run",
    "preflight",
    "start_run",
    "cancel_run",
    "active_run",
    "list_projects",
    "load_project",
    "read_revision",
    "save_section",
    "evaluate_section",
    "revise_section",
    "run_panel",
    "run_improve",
    "export_essay",
    "delete_project",
    "set_api_key",
    "has_api_key",
    "delete_api_key",
    "test_api_key",
    "get_settings",
    "save_settings",
    "confirm_quit",
];

/// `tauri::generate_context!` embeds the built front end from `../dist`. So
/// that `cargo test --workspace` works before anyone runs `npm run build`, put
/// a placeholder page there when it's missing. `npm run build` replaces it.
fn ensure_frontend_dist() {
    let dist = std::path::Path::new("../dist");
    let index = dist.join("index.html");
    println!("cargo:rerun-if-changed=../dist/index.html");
    if index.exists() {
        return;
    }
    let page = "<!doctype html><meta charset=\"utf-8\"><title>autoessay</title>\n\
<p>The front end hasn't been built. Run <code>npm run build</code> in rust/apps/desktop.</p>\n";
    if let Err(error) = std::fs::create_dir_all(dist).and_then(|()| std::fs::write(&index, page)) {
        println!("cargo:warning=couldn't write a placeholder front end: {error}");
    }
}

fn main() {
    ensure_frontend_dist();
    let attributes = tauri_build::Attributes::new()
        .app_manifest(tauri_build::AppManifest::new().commands(COMMANDS));
    if let Err(error) = tauri_build::try_build(attributes) {
        println!("cargo:warning=tauri build failed: {error}");
        std::process::exit(1);
    }
}
