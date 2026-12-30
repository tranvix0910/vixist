//! Vixist desktop app: Tauri shell over vixist-core.

mod commands;
// Shared with `vx`: the UAC wrapper and the elevated process are this same binary.
#[path = "../../../cli/src/elevate.rs"]
mod elevate;
mod packages;

const PLACEHOLDER_PUBKEY: &str = "REPLACE_WITH_TAURI_UPDATER_PUBLIC_KEY";

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    if let Some(code) = elevate::main(&args) {
        std::process::exit(code);
    }
    // Before any thread starts: set_var is not thread safe.
    if let (true, Some(home), Some(path)) = (
        cfg!(target_os = "macos"),
        dirs::home_dir(),
        std::env::var_os("PATH"),
    ) {
        std::env::set_var("PATH", tool_path(&path, &home));
    }
    tauri::Builder::default()
        .plugin(tauri_plugin_dialog::init())
        .plugin(tauri_plugin_opener::init())
        .plugin(tauri_plugin_updater::Builder::new().build())
        .manage(vixist_core::job::JobRunner::default())
        .setup(|app| {
            // Release builds only: dev builds have no signed update to compare against.
            // Skipped until a real updater key replaces the placeholder (docs/RELEASING.md).
            let has_key = !include_str!("../tauri.conf.json").contains(PLACEHOLDER_PUBKEY);
            if !cfg!(debug_assertions) && has_key {
                let handle = app.handle().clone();
                tauri::async_runtime::spawn(async move {
                    if let Err(e) = update(handle).await {
                        eprintln!("update check failed: {e}");
                    }
                });
            }
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            commands::start_scan,
            commands::list_global,
            commands::get_cached,
            commands::get_cached_global,
            commands::plan_clean,
            commands::execute_clean,
            commands::usage_history,
            commands::get_settings,
            commands::save_settings,
            commands::check_full_disk_access,
            commands::disk_space,
            commands::reveal_path,
            packages::list_managers,
            packages::list_packages,
            packages::list_outdated,
            packages::search_packages,
            packages::preview_operation,
            packages::run_operation,
            packages::cancel_operation,
            packages::operation_history,
        ])
        .run(tauri::generate_context!())
        .expect("error while running tauri application");
}

/// `path` plus the usual package manager bin dirs that exist and are missing from it. An app
/// started from Finder or the Dock gets launchd's `/usr/bin:/bin:/usr/sbin:/sbin` only.
fn tool_path(path: &std::ffi::OsStr, home: &std::path::Path) -> std::ffi::OsString {
    use std::path::PathBuf;
    let mut dirs: Vec<PathBuf> = std::env::split_paths(path).collect();
    let env_bin = |var: &str, sub: &str| std::env::var_os(var).map(|v| PathBuf::from(v).join(sub));
    let extra = [
        Some(PathBuf::from("/opt/homebrew/bin")),
        Some(PathBuf::from("/usr/local/bin")),
        env_bin("CARGO_HOME", "bin").or(Some(home.join(".cargo/bin"))),
        Some(home.join(".local/bin")),
        env_bin("BUN_INSTALL", "bin").or(Some(home.join(".bun/bin"))),
        env_bin("PNPM_HOME", "").or(Some(home.join("Library/pnpm"))),
        Some(home.join(".npm-global/bin")),
        Some(home.join(".volta/bin")),
    ];
    for d in extra.into_iter().flatten() {
        if d.is_dir() && !dirs.contains(&d) {
            dirs.push(d);
        }
    }
    std::env::join_paths(dirs).unwrap_or_else(|_| path.to_os_string())
}

/// Download and install a newer release from the updater endpoint, then restart.
async fn update(app: tauri::AppHandle) -> tauri_plugin_updater::Result<()> {
    use tauri_plugin_updater::UpdaterExt;
    if let Some(update) = app.updater()?.check().await? {
        update.download_and_install(|_, _| {}, || {}).await?;
        app.restart();
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    // tool_path only runs on macOS; the fixture PATH uses `:`.
    #[cfg(unix)]
    #[test]
    fn tool_path_appends_existing_bin_dirs_once() {
        let home = tempfile::tempdir().unwrap();
        std::fs::create_dir_all(home.path().join(".local/bin")).unwrap();
        let base = std::ffi::OsString::from("/usr/bin:/bin");
        let got = super::tool_path(&base, home.path());
        let dirs: Vec<_> = std::env::split_paths(&got).collect();
        assert_eq!(
            dirs[..2],
            [std::path::PathBuf::from("/usr/bin"), "/bin".into()]
        );
        assert!(dirs.contains(&home.path().join(".local/bin")));
        assert!(
            !dirs.contains(&home.path().join(".bun/bin")),
            "missing dirs are skipped"
        );
        assert_eq!(super::tool_path(&got, home.path()), got);
    }
}
