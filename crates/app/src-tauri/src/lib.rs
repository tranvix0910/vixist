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
        // Before Homebrew, as in a terminal where nvm or fnm is set up.
        nvm_bin(&env_bin("NVM_DIR", "").unwrap_or_else(|| home.join(".nvm"))),
        fnm_bin(home),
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

/// `bin` of nvm's default Node version, or of the newest one when no default is set.
fn nvm_bin(nvm: &std::path::Path) -> Option<std::path::PathBuf> {
    let numbers = |v: &str| -> Option<Vec<u64>> {
        let v = v.strip_prefix('v').unwrap_or(v);
        v.split('.').map(|n| n.parse().ok()).collect()
    };
    // Aliases can name other aliases: default -> lts/* -> lts/jod -> v22.1.0.
    let mut want = String::from("default");
    for _ in 0..5 {
        match std::fs::read_to_string(nvm.join("alias").join(&want)) {
            Ok(next) => want = next.trim().to_string(),
            Err(_) => break,
        }
    }
    if want == "system" {
        return None;
    }
    // "22" means the newest 22.x; names such as "node" or "stable" mean the newest of all.
    let wanted = numbers(&want).unwrap_or_default();
    std::fs::read_dir(nvm.join("versions/node"))
        .ok()?
        .flatten()
        .filter_map(|e| Some((numbers(e.file_name().to_str()?)?, e.path())))
        .filter(|(v, _)| v.starts_with(&wanted))
        .max()
        .map(|(_, dir)| dir.join("bin"))
}

/// `bin` of fnm's default Node version.
fn fnm_bin(home: &std::path::Path) -> Option<std::path::PathBuf> {
    std::env::var_os("FNM_DIR")
        .map(std::path::PathBuf::from)
        .into_iter()
        .chain(
            [
                "Library/Application Support/fnm",
                ".local/share/fnm",
                ".fnm",
            ]
            .map(|d| home.join(d)),
        )
        .map(|d| d.join("aliases/default/bin"))
        .find(|d| d.is_dir())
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
    #[test]
    fn nvm_bin_resolves_the_default_alias() {
        let dir = tempfile::tempdir().unwrap();
        let nvm = dir.path();
        assert_eq!(super::nvm_bin(nvm), None, "nvm is not installed");
        for v in ["v9.11.2", "v20.3.1", "v22.1.0", "v22.10.0", "v23.0.0"] {
            std::fs::create_dir_all(nvm.join("versions/node").join(v).join("bin")).unwrap();
        }
        std::fs::create_dir_all(nvm.join("alias/lts")).unwrap();
        std::fs::write(nvm.join("alias/lts/jod"), "v22.1.0\n").unwrap();
        let bin = |v: &str| Some(nvm.join("versions/node").join(v).join("bin"));
        assert_eq!(super::nvm_bin(nvm), bin("v23.0.0"), "no default: newest");
        for (alias, want) in [
            ("v20.3.1", bin("v20.3.1")),
            ("22", bin("v22.10.0")),
            ("lts/jod", bin("v22.1.0")),
            ("node", bin("v23.0.0")),
            ("18", None),
            ("system", None),
        ] {
            std::fs::write(nvm.join("alias/default"), format!("{alias}\n")).unwrap();
            assert_eq!(super::nvm_bin(nvm), want, "{alias}");
        }
    }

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
