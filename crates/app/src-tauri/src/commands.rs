//! Tauri commands. Names and payloads are the contract mirrored in `src/lib/api.ts`.
//!
//! Events emitted by `start_scan`: `scan://found` (Artifact), `scan://progress`
//! (`{dirs_seen, bytes}`), `scan://done` (ScanSummary).
//!
//! Commands that touch the disk use `#[tauri::command(async)]` so they run off the UI thread.

use std::path::PathBuf;
use std::sync::{mpsc, Mutex};

use serde_json::json;
use tauri::{AppHandle, Emitter};
use vixist_core::cache::ScanCache;
use vixist_core::clean::{self, CleanOpts, CleanPlan, CleanReport};
use vixist_core::history;
use vixist_core::scan::{self, ScanEvent, ScanOpts};
use vixist_core::settings::Settings;
use vixist_core::{safety, stale, Artifact};

pub const EVENT_FOUND: &str = "scan://found";
pub const EVENT_PROGRESS: &str = "scan://progress";
pub const EVENT_DONE: &str = "scan://done";
pub const EVENT_CLEAN_PROGRESS: &str = "clean://progress";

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
            protected_paths: settings.protected_paths.clone(),
            known_sizes: cached_sizes(),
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
                        // Stale changes the rating.
                        safety::rate(&mut found, &settings.protected_paths);
                        if let Err(e) = store_cache(roots, &found) {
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
/// The result is kept for `plan_clean` and `execute_clean` and stored in the scan cache.
#[tauri::command(async)]
pub fn list_global() -> Vec<Artifact> {
    let arts = global_artifacts();
    set_global(arts.clone());
    arts
}

/// The last stored global listing, shown at launch while `list_global` runs.
#[derive(serde::Serialize)]
pub struct CachedGlobal {
    artifacts: Vec<Artifact>,
    /// Unix seconds.
    listed_at: u64,
}

#[tauri::command(async)]
pub fn get_cached_global() -> CmdResult<Option<CachedGlobal>> {
    let Some(p) = ScanCache::default_path().filter(|p| p.exists()) else {
        return Ok(None);
    };
    let cache = ScanCache::open(&p).map_err(err)?;
    Ok(
        cached_global(&cache)?.map(|(artifacts, listed_at)| CachedGlobal {
            artifacts,
            listed_at,
        }),
    )
}

/// Artifacts from the last scan stored in the scan cache.
#[tauri::command(async)]
pub fn get_cached() -> CmdResult<Vec<Artifact>> {
    load_cache()
}

/// Dry-run plan for cleaning the artifacts at `paths`. Paths that are not known
/// artifacts land in `refused`, so the frontend can never make us delete an arbitrary path.
#[tauri::command(async)]
pub fn plan_clean(paths: Vec<String>, permanent: bool) -> CmdResult<CleanPlan> {
    let mut known = load_cache()?;
    known.extend(last_global());
    Ok(clean_plan(&paths, &known, true, permanent))
}

/// Clean the known artifacts at `paths` and drop them from the cache.
#[tauri::command(async)]
pub fn execute_clean(
    app: AppHandle,
    paths: Vec<String>,
    permanent: bool,
) -> CmdResult<CleanReport> {
    let mut known = load_cache()?;
    known.extend(last_global());
    let plan = clean_plan(&paths, &known, false, permanent);
    // At most ~10 events a second: a big node_modules reports every 256 files.
    let mut last = std::time::Instant::now() - std::time::Duration::from_secs(1);
    // execute() re-checks every item on disk, so a stale listing cannot widen what is removed.
    let report = clean::execute_with(&plan, &vixist_providers::all(), &mut |p| {
        let new_item = p.files == 0 && p.freed_bytes == 0;
        if new_item || last.elapsed() >= std::time::Duration::from_millis(100) {
            last = std::time::Instant::now();
            let _ = app.emit(EVENT_CLEAN_PROGRESS, p);
        }
    });
    let p = ScanCache::default_path().ok_or("no data directory")?;
    let mut cache = ScanCache::open(&p).map_err(err)?;
    for path in &report.cleaned {
        cache.invalidate(path).map_err(err)?;
    }
    // History is a nice-to-have: never fail a finished clean over it.
    let now = history::now();
    let logged = cache
        .record_clean(&history::CleanEvent::from_report(&report, permanent, now))
        .and_then(|()| cache.record_snapshot(now));
    if let Err(e) = logged {
        eprintln!("vixist: could not save usage history: {e}");
    }
    Ok(report)
}

/// Disk usage over `range`, for the Overview chart.
#[tauri::command(async)]
pub fn usage_history(range: history::Range) -> CmdResult<history::History> {
    let p = ScanCache::default_path().ok_or("no data directory")?;
    ScanCache::open(&p)
        .and_then(|c| c.usage_history(range, history::now()))
        .map_err(err)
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

/// Size and free space of the disk that holds the home folder.
#[tauri::command]
pub fn disk_space() -> CmdResult<vixist_core::disk::DiskSpace> {
    let home = dirs::home_dir().ok_or("home folder not found")?;
    vixist_core::disk::space(&home).map_err(err)
}

/// Show `path` in Finder / Explorer, selected.
#[tauri::command]
pub fn reveal_path(path: String) -> CmdResult<()> {
    tauri_plugin_opener::reveal_item_in_dir(path).map_err(err)
}

/// Settings from disk. A broken file falls back to defaults so the app stays usable
/// and saving from the Settings view overwrites it.
fn load_settings() -> CmdResult<Settings> {
    Ok(Settings::default_path()
        .map(|p| {
            Settings::load(&p).unwrap_or_else(|e| {
                eprintln!("vixist: {}: {e}; using default settings", p.display());
                Settings::default()
            })
        })
        .unwrap_or_default())
}

/// The last scan, re-rated: rows cached before ratings existed or before a settings change.
fn load_cache() -> CmdResult<Vec<Artifact>> {
    let mut arts = match ScanCache::default_path() {
        Some(p) if p.exists() => ScanCache::open(&p).and_then(|c| c.load()).map_err(err)?,
        _ => Vec::new(),
    };
    safety::rate(&mut arts, &protected_paths());
    Ok(arts)
}

fn protected_paths() -> Vec<String> {
    load_settings()
        .map(|s| s.protected_paths)
        .unwrap_or_default()
}

/// Sizes from the last scan, reused for artifacts whose root dir did not change.
fn cached_sizes() -> std::collections::HashMap<PathBuf, (u64, std::time::SystemTime)> {
    ScanCache::default_path()
        .filter(|p| p.exists())
        .and_then(|p| ScanCache::open(&p).and_then(|c| c.known_sizes()).ok())
        .unwrap_or_default()
}

fn store_cache(roots: &[PathBuf], arts: &[Artifact]) -> CmdResult<()> {
    let p = ScanCache::default_path().ok_or("no data directory")?;
    ScanCache::open(&p)
        .and_then(|mut c| {
            c.store(roots, arts)?;
            c.record_snapshot(history::now())
        })
        .map_err(err)
}

/// Last `list_global` result; listing every provider can take tens of seconds.
static GLOBAL: Mutex<Option<Vec<Artifact>>> = Mutex::new(None);

fn lock_global() -> std::sync::MutexGuard<'static, Option<Vec<Artifact>>> {
    GLOBAL.lock().unwrap_or_else(|e| e.into_inner())
}

/// Relist one provider's global artifacts after a package operation and swap them into the
/// last global listing, so `plan_clean` never sees removed packages.
pub fn rescan_provider(id: &str) {
    let Some(p) = vixist_providers::all().into_iter().find(|p| p.id() == id) else {
        return;
    };
    let mut fresh = p.list_global().unwrap_or_else(|e| {
        eprintln!("vixist: {e}");
        Vec::new()
    });
    safety::rate(&mut fresh, &protected_paths());
    let mut arts = last_global();
    arts.retain(|a| a.provider != id);
    arts.extend(fresh);
    set_global(arts);
}

/// Keep `arts` as the last global listing, in memory and in the scan cache.
fn set_global(arts: Vec<Artifact>) {
    let stored = ScanCache::default_path()
        .ok_or_else(|| "no data directory".to_string())
        .and_then(|p| ScanCache::open(&p).map_err(err))
        .and_then(|mut c| {
            c.store_global(&arts)
                .and_then(|()| c.record_snapshot(history::now()))
                .map_err(err)
        });
    if let Err(e) = stored {
        eprintln!("vixist: could not save global listing: {e}");
    }
    *lock_global() = Some(arts);
}

/// The stored global listing, re-rated for the current settings.
fn cached_global(cache: &ScanCache) -> CmdResult<Option<(Vec<Artifact>, u64)>> {
    let mut row = cache.load_global().map_err(err)?;
    if let Some((arts, _)) = row.as_mut() {
        safety::rate(arts, &protected_paths());
    }
    Ok(row)
}

/// The last global listing: this run's, else the stored one, else listed now.
fn last_global() -> Vec<Artifact> {
    if let Some(arts) = lock_global().clone() {
        return arts;
    }
    let stored = ScanCache::default_path()
        .filter(|p| p.exists())
        .and_then(|p| ScanCache::open(&p).ok())
        .and_then(|c| cached_global(&c).ok().flatten());
    match stored {
        Some((arts, _)) => {
            *lock_global() = Some(arts.clone());
            arts
        }
        None => list_global(),
    }
}

fn global_artifacts() -> Vec<Artifact> {
    let (arts, errors) = scan::list_global(&vixist_providers::all(), &protected_paths());
    for e in errors {
        eprintln!("vixist: {e}");
    }
    arts
}

/// Plan over `known` (cached scan plus global listing); unknown paths are refused.
fn clean_plan(paths: &[String], known: &[Artifact], dry_run: bool, permanent: bool) -> CleanPlan {
    let paths: Vec<PathBuf> = paths.iter().map(PathBuf::from).collect();
    clean::plan_paths(&paths, known, &CleanOpts { dry_run, permanent })
}

#[cfg(test)]
mod tests {
    use super::*;
    use vixist_core::{ArtifactKind, Scope};

    /// An absolute path on every OS (`/p/x` is not absolute on Windows). Never touched.
    fn abs(rel: &str) -> String {
        std::env::temp_dir()
            .join("vixist-test-p")
            .join(rel)
            .to_string_lossy()
            .into_owned()
    }

    fn art(rel: &str) -> Artifact {
        Artifact {
            provider: "npm".into(),
            name: "node_modules".into(),
            version: None,
            path: PathBuf::from(abs(rel)),
            scope: Scope::Project(PathBuf::from(abs(""))),
            kind: ArtifactKind::Dependencies,
            size: 1,
            last_used: None,
            stale: false,
            safety: Default::default(),
            safety_reason: String::new(),
        }
    }

    #[test]
    fn clean_plan_refuses_unknown_paths() {
        let known = vec![art("node_modules"), art("target")];
        let paths = [abs("target"), abs("target"), abs("other")];
        let plan = clean_plan(&paths, &known, true, false);
        assert_eq!(plan.items, vec![art("target")]);
        assert_eq!(plan.refused.len(), 1);
        assert_eq!(plan.refused[0].path, PathBuf::from(abs("other")));
    }

    #[test]
    fn clean_plan_accepts_path_known_only_from_cached_global() {
        let dir = tempfile::tempdir().unwrap();
        let db = dir.path().join("c.sqlite");
        let mut g = art("npm-cache");
        g.scope = Scope::Cache;
        ScanCache::open(&db)
            .unwrap()
            .store_global(std::slice::from_ref(&g))
            .unwrap();
        // A fresh process: nothing in memory, only the stored listing.
        let (known, _) = cached_global(&ScanCache::open(&db).unwrap())
            .unwrap()
            .unwrap();
        let plan = clean_plan(&[abs("npm-cache"), abs("other")], &known, true, false);
        assert_eq!(plan.items.len(), 1);
        assert_eq!(plan.items[0].path, g.path);
        assert_eq!(plan.refused.len(), 1);
    }

    #[test]
    fn plan_contract_serializes_snake_case() {
        let plan = clean::plan(&[art("x")], &CleanOpts::default());
        let v = serde_json::to_value(plan).unwrap();
        assert_eq!(v["total_bytes"], 1);
        assert_eq!(v["items"][0]["kind"], "dependencies");
        assert!(v["refused"].as_array().unwrap().is_empty());
    }
}
