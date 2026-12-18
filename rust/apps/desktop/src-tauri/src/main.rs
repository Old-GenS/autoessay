// Hide the console window on Windows in release builds.
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

fn main() {
    if let Err(error) = autoessay_desktop_lib::run() {
        eprintln!("autoessay could not start: {error}");
        std::process::exit(1);
    }
}
