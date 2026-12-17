//! Vixist desktop app: Tauri shell over vixist-core.

mod commands;

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    tauri::Builder::default()
        .plugin(tauri_plugin_dialog::init())
        .plugin(tauri_plugin_opener::init())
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
        ])
        .run(tauri::generate_context!())
        .expect("error while running tauri application");
}
