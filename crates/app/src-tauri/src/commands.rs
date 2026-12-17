//! Tauri commands. Names and payloads are the contract mirrored in `src/lib/api.ts`.
//!
//! Events emitted by `start_scan`: `scan://found` (Artifact), `scan://progress`
//! (`{dirs_seen, bytes}`), `scan://done` (ScanSummary).

use tauri::{AppHandle, Emitter};
use vixist_core::clean::{CleanPlan, CleanReport};
use vixist_core::scan::ScanSummary;
use vixist_core::settings::Settings;
use vixist_core::Artifact;

pub const EVENT_FOUND: &str = "scan://found";
pub const EVENT_PROGRESS: &str = "scan://progress";
pub const EVENT_DONE: &str = "scan://done";

/// Start a scan of `roots` (settings roots when `None`); results arrive as events.
#[tauri::command]
pub fn start_scan(app: AppHandle, roots: Option<Vec<String>>) -> Result<(), String> {
    let _ = (roots, EVENT_FOUND, EVENT_PROGRESS);
    app.emit(EVENT_DONE, ScanSummary::default())
        .map_err(|e| e.to_string())
}

#[tauri::command]
pub fn list_global() -> Vec<Artifact> {
    Vec::new()
}

/// Artifacts from the last scan stored in the scan cache.
#[tauri::command]
pub fn get_cached() -> Vec<Artifact> {
    Vec::new()
}

/// Dry-run plan for cleaning the artifacts at `paths` (must be known artifacts).
#[tauri::command]
pub fn plan_clean(paths: Vec<String>, permanent: bool) -> CleanPlan {
    let _ = paths;
    CleanPlan {
        dry_run: true,
        permanent,
        ..CleanPlan::default()
    }
}

#[tauri::command]
pub fn execute_clean(paths: Vec<String>, permanent: bool) -> CleanReport {
    let _ = (paths, permanent);
    CleanReport::default()
}

#[tauri::command]
pub fn get_settings() -> Settings {
    Settings::default()
}

#[tauri::command]
pub fn save_settings(settings: Settings) -> Result<(), String> {
    let _ = settings;
    Ok(())
}

/// macOS: whether the app can read Full Disk Access protected folders. Always true elsewhere.
#[tauri::command]
pub fn check_full_disk_access() -> bool {
    true
}

/// Show `path` in Finder / Explorer.
#[tauri::command]
pub fn reveal_path(path: String) -> Result<(), String> {
    let _ = path;
    Ok(())
}
