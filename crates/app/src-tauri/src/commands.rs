//! Tauri commands. Names and payloads are the contract mirrored in `src/lib/api.ts`.
//!
//! Events emitted by `start_scan`: `scan://found` (Artifact), `scan://progress`
//! (`{dirs_seen, bytes}`), `scan://done` (ScanSummary).
//!
//! Commands that touch the disk use `#[tauri::command(async)]` so they run off the UI thread.

use std::collections::HashSet;
use std::path::PathBuf;
use std::sync::mpsc;

use serde_json::json;
use tauri::{AppHandle, Emitter};
use vixist_core::cache::ScanCache;
use vixist_core::clean::{self, CleanOpts, CleanPlan, CleanReport};
use vixist_core::scan::{self, ScanEvent, ScanOpts};
use vixist_core::settings::Settings;
use vixist_core::{stale, Artifact};

pub const EVENT_FOUND: &str = "scan://found";
pub const EVENT_PROGRESS: &str = "scan://progress";
pub const EVENT_DONE: &str = "scan://done";

type CmdResult<T> = Result<T, String>;

fn err(e: impl std::fmt::Display) -> String {
    e.to_string()
}

/// Start a scan of `roots` (settings roots when `None`); results arrive as events.
/// Returns at once; the scan runs on a background thread and its results replace the cache.
#[tauri::command]
pub fn start_scan(app: AppHandle, roots: Option<Vec<String>>) -> CmdResult<()> {
    let settings = load_settings()?;
    let roots: Vec<PathBuf> = match roots {
        Some(r) => r.into_iter().map(PathBuf::from).collect(),
        None => settings.scan_roots.clone(),
    };
    if let Some(bad) = roots.iter().find(|r| !r.is_absolute()) {
        return Err(format!("scan root must be absolute: {}", bad.display()));
    }
    std::thread::spawn(move || {
        let providers = vixist_providers::all();
        let opts = ScanOpts {
            ignore: settings.ignore,
        };
        let (tx, rx) = mpsc::channel();
        let mut found = Vec::new();
        let (roots, providers, opts) = (&roots, &providers, &opts);
        std::thread::scope(|s| {
            // `tx` moves into the worker, so `rx` ends when the scan returns.
            s.spawn(move || scan::scan(roots, providers, opts, &tx));
            for ev in rx {
                // Emit errors only mean the window is gone; keep draining so the scan ends.
                let _ = match ev {
                    ScanEvent::Found(a) => {
                        let r = app.emit(EVENT_FOUND, &a);
                        found.push(a);
                        r
                    }
                    ScanEvent::Progress { dirs_seen, bytes } => app.emit(
                        EVENT_PROGRESS,
                        json!({ "dirs_seen": dirs_seen, "bytes": bytes }),
                    ),
                    ScanEvent::Done(summary) => {
                        stale::mark_stale(&mut found, settings.stale_days);
                        if let Err(e) = store_cache(&found) {
                            eprintln!("vixist: could not save scan cache: {e}");
                        }
                        app.emit(EVENT_DONE, summary)
                    }
                };
            }
        });
    });
    Ok(())
}

/// Global packages and caches from every provider, listed in parallel.
#[tauri::command(async)]
pub fn list_global() -> Vec<Artifact> {
    global_artifacts()
}

/// Artifacts from the last scan stored in the scan cache.
#[tauri::command(async)]
pub fn get_cached() -> CmdResult<Vec<Artifact>> {
    load_cache()
}

/// Dry-run plan for cleaning the artifacts at `paths` (must be known artifacts).
#[tauri::command(async)]
pub fn plan_clean(paths: Vec<String>, permanent: bool) -> CmdResult<CleanPlan> {
    let items = pick_known(known_artifacts()?, &paths)?;
    Ok(clean::plan(
        &items,
        &CleanOpts {
            dry_run: true,
            permanent,
        },
    ))
}

/// Clean the artifacts at `paths` (must be known artifacts) and drop them from the cache.
#[tauri::command(async)]
pub fn execute_clean(paths: Vec<String>, permanent: bool) -> CmdResult<CleanReport> {
    let cached = load_cache()?;
    let mut known = cached.clone();
    known.extend(global_artifacts());
    let items = pick_known(known, &paths)?;
    let plan = clean::plan(
        &items,
        &CleanOpts {
            dry_run: false,
            permanent,
        },
    );
    let report = clean::execute(&plan, &vixist_providers::all());
    let left: Vec<_> = cached
        .into_iter()
        .filter(|a| !report.cleaned.contains(&a.path))
        .collect();
    store_cache(&left)?;
    Ok(report)
}

#[tauri::command]
pub fn get_settings() -> CmdResult<Settings> {
    load_settings()
}

#[tauri::command]
pub fn save_settings(settings: Settings) -> CmdResult<()> {
    let path = Settings::default_path().ok_or("no config directory")?;
    settings.save(&path).map_err(err)
}

/// macOS: whether the app can read Full Disk Access protected folders. Always true elsewhere.
#[tauri::command]
pub fn check_full_disk_access() -> bool {
    #[cfg(target_os = "macos")]
    {
        let Some(home) = dirs::home_dir() else {
            return true;
        };
        let probes = ["Library/Safari", "Library/Mail"].map(|p| home.join(p));
        !probes.iter().any(|p| {
            std::fs::read_dir(p).is_err_and(|e| e.kind() == std::io::ErrorKind::PermissionDenied)
        })
    }
    #[cfg(not(target_os = "macos"))]
    true
}

/// Show `path` in Finder / Explorer, selected.
#[tauri::command]
pub fn reveal_path(path: String) -> CmdResult<()> {
    tauri_plugin_opener::reveal_item_in_dir(path).map_err(err)
}

fn load_settings() -> CmdResult<Settings> {
    match Settings::default_path() {
        Some(p) => Settings::load(&p).map_err(err),
        None => Ok(Settings::default()),
    }
}

fn load_cache() -> CmdResult<Vec<Artifact>> {
    match ScanCache::default_path() {
        Some(p) if p.exists() => ScanCache::open(&p).and_then(|c| c.load()).map_err(err),
        _ => Ok(Vec::new()),
    }
}

fn store_cache(arts: &[Artifact]) -> CmdResult<()> {
    let p = ScanCache::default_path().ok_or("no data directory")?;
    ScanCache::open(&p)
        .and_then(|mut c| c.store(arts))
        .map_err(err)
}

fn global_artifacts() -> Vec<Artifact> {
    let (arts, errors) = scan::list_global(&vixist_providers::all());
    for e in errors {
        eprintln!("vixist: {e}");
    }
    arts
}

/// Everything clean may remove: the cached scan plus global packages and caches.
fn known_artifacts() -> CmdResult<Vec<Artifact>> {
    let mut known = load_cache()?;
    known.extend(global_artifacts());
    Ok(known)
}

/// The known artifacts at `paths`. Any path that is not a known artifact is an error, so
/// the frontend can never make us delete an arbitrary path.
fn pick_known(known: Vec<Artifact>, paths: &[String]) -> CmdResult<Vec<Artifact>> {
    let mut seen = HashSet::new();
    let mut out = Vec::new();
    for p in paths.iter().map(PathBuf::from) {
        if !seen.insert(p.clone()) {
            continue;
        }
        match known.iter().find(|a| a.path == p) {
            Some(a) => out.push(a.clone()),
            None => return Err(format!("not a known artifact: {}", p.display())),
        }
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;
    use vixist_core::{ArtifactKind, Scope};

    fn art(path: &str) -> Artifact {
        Artifact {
            provider: "npm".into(),
            name: "node_modules".into(),
            version: None,
            path: PathBuf::from(path),
            scope: Scope::Project(PathBuf::from("/p")),
            kind: ArtifactKind::Dependencies,
            size: 1,
            last_used: None,
            stale: false,
        }
    }

    #[test]
    fn pick_known_rejects_unknown_paths() {
        let known = vec![art("/p/node_modules"), art("/p/target")];
        let picked = pick_known(known.clone(), &["/p/target".into(), "/p/target".into()]).unwrap();
        assert_eq!(picked, vec![art("/p/target")]);
        assert!(pick_known(known.clone(), &["/p".into()]).is_err());
        assert!(pick_known(known, &["/p/target".into(), "/etc".into()]).is_err());
    }

    #[test]
    fn plan_contract_serializes_snake_case() {
        let plan = clean::plan(&[art("/p/x")], &CleanOpts::default());
        let v = serde_json::to_value(plan).unwrap();
        assert_eq!(v["total_bytes"], 1);
        assert_eq!(v["items"][0]["kind"], "dependencies");
    }
}
