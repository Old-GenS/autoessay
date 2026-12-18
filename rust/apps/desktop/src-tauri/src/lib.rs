//! autoessay desktop app: a Tauri 2 shell around `autoessay-pipeline`.
//!
//! The window talks to Rust only through the commands in [`commands`]; a
//! run's progress streams back over a Tauri channel. The OpenRouter key stays
//! in the system credential store and never reaches the window.

pub mod commands;
pub mod engine;
pub mod error;
pub mod keys;
pub mod settings;

use std::sync::Arc;

use tauri::{Emitter, Manager, WindowEvent};

use crate::commands::{AppState, CLOSE_REQUESTED_EVENT};
use crate::keys::OsKeyStore;

/// Start the app. Returns an error instead of panicking when Tauri cannot
/// start (for example when WebView2 is missing).
pub fn run() -> Result<(), tauri::Error> {
    tauri::Builder::default()
        .plugin(tauri_plugin_dialog::init())
        .plugin(tauri_plugin_opener::init())
        .plugin(tauri_plugin_window_state::Builder::default().build())
        .setup(|app| {
            let config_dir = app.path().app_config_dir()?;
            let state = AppState::new(config_dir.join("settings.json"), Arc::new(OsKeyStore));
            app.manage(state);
            Ok(())
        })
        .on_window_event(|window, event| {
            if let WindowEvent::CloseRequested { api, .. } = event {
                let busy = window
                    .try_state::<AppState>()
                    .is_some_and(|state| state.jobs.active().is_some());
                if busy {
                    // Ask the window to confirm; it calls `confirm_quit`.
                    api.prevent_close();
                    let _ = window.emit(CLOSE_REQUESTED_EVENT, ());
                }
            }
        })
        .invoke_handler(tauri::generate_handler![
            commands::list_styles,
            commands::plan_run,
            commands::preflight,
            commands::start_run,
            commands::cancel_run,
            commands::active_run,
            commands::list_projects,
            commands::load_project,
            commands::read_revision,
            commands::save_section,
            commands::evaluate_section,
            commands::revise_section,
            commands::run_panel,
            commands::run_improve,
            commands::export_essay,
            commands::delete_project,
            commands::set_api_key,
            commands::has_api_key,
            commands::delete_api_key,
            commands::test_api_key,
            commands::get_settings,
            commands::save_settings,
            commands::confirm_quit,
        ])
        .run(tauri::generate_context!())
}
