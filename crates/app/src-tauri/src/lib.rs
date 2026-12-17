//! Vixist desktop app: Tauri shell over vixist-core.

mod commands;
mod packages;

const PLACEHOLDER_PUBKEY: &str = "REPLACE_WITH_TAURI_UPDATER_PUBLIC_KEY";

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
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
            commands::plan_clean,
            commands::execute_clean,
            commands::get_settings,
            commands::save_settings,
            commands::check_full_disk_access,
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

/// Download and install a newer release from the updater endpoint, then restart.
async fn update(app: tauri::AppHandle) -> tauri_plugin_updater::Result<()> {
    use tauri_plugin_updater::UpdaterExt;
    if let Some(update) = app.updater()?.check().await? {
        update.download_and_install(|_, _| {}, || {}).await?;
        app.restart();
    }
    Ok(())
}
