//! Safe clean engine (issue #18).

use std::path::{Component, Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

use serde::{Deserialize, Serialize};

use crate::{Artifact, CleanCommand, Provider};

/// How to clean.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct CleanOpts {
    /// Only report what would be removed.
    pub dry_run: bool,
    /// Delete permanently instead of moving to Trash / Recycle Bin.
    pub permanent: bool,
}

/// What a clean would do. Shown to the user before executing.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct CleanPlan {
    pub items: Vec<Artifact>,
    pub total_bytes: u64,
    pub dry_run: bool,
    pub permanent: bool,
    /// Requested paths that will not be touched, with the reason.
    #[serde(default)]
    pub refused: Vec<CleanFailure>,
}

/// A path that could not be cleaned.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CleanFailure {
    pub path: PathBuf,
    pub error: String,
}

/// Outcome of [`execute`].
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct CleanReport {
    pub cleaned: Vec<PathBuf>,
    pub failed: Vec<CleanFailure>,
    pub freed_bytes: u64,
    pub dry_run: bool,
}

/// Build a plan for removing `artifacts`. Does not touch the disk.
///
/// Duplicate paths are merged. Paths that must never be removed (root, home or one
/// of its ancestors, well-known user and system folders, relative paths) are moved
/// to [`CleanPlan::refused`].
pub fn plan(artifacts: &[Artifact], opts: &CleanOpts) -> CleanPlan {
    let mut out = CleanPlan {
        dry_run: opts.dry_run,
        permanent: opts.permanent,
        ..CleanPlan::default()
    };
    for a in artifacts {
        if out.items.iter().any(|i| i.path == a.path) {
            continue;
        }
        match protected_reason(&a.path) {
            Some(why) => out.refused.push(CleanFailure {
                path: a.path.clone(),
                error: why.into(),
            }),
            None => {
                out.total_bytes += a.size;
                out.items.push(a.clone());
            }
        }
    }
    out
}

/// Like [`plan`], for paths picked by a user: each path must equal the `path` of a
/// detected artifact in `known`, anything else is refused.
pub fn plan_paths(paths: &[PathBuf], known: &[Artifact], opts: &CleanOpts) -> CleanPlan {
    let mut found = Vec::new();
    let mut unknown = Vec::new();
    for p in paths {
        match known.iter().find(|a| &a.path == p) {
            Some(a) => found.push(a.clone()),
            None => unknown.push(CleanFailure {
                path: p.clone(),
                error: "not a detected artifact".into(),
            }),
        }
    }
    let mut out = plan(&found, opts);
    out.refused.extend(unknown);
    out
}

/// Why `path` must never be removed, or `None` when it may be.
fn protected_reason(path: &Path) -> Option<&'static str> {
    if !path.is_absolute() || path.components().any(|c| matches!(c, Component::ParentDir)) {
        return Some("path must be absolute and normalized");
    }
    if path.parent().is_none() {
        return Some("refusing to remove a filesystem root");
    }
    if dirs::home_dir().is_some_and(|h| h.starts_with(path)) {
        return Some("refusing to remove the home directory or its parent");
    }
    let user_dirs = [
        dirs::config_dir(),
        dirs::data_dir(),
        dirs::data_local_dir(),
        dirs::cache_dir(),
        dirs::desktop_dir(),
        dirs::document_dir(),
        dirs::download_dir(),
        dirs::picture_dir(),
        dirs::audio_dir(),
        dirs::video_dir(),
    ];
    if user_dirs.iter().flatten().any(|d| d == path)
        || SYSTEM_DIRS.iter().any(|d| path == Path::new(d))
    {
        return Some("refusing to remove a system or user folder");
    }
    None
}

#[cfg(target_os = "macos")]
const SYSTEM_DIRS: &[&str] = &[
    "/Applications",
    "/Library",
    "/System",
    "/Users",
    "/Volumes",
    "/bin",
    "/cores",
    "/dev",
    "/etc",
    "/opt",
    "/opt/homebrew",
    "/private",
    "/sbin",
    "/tmp",
    "/usr",
    "/usr/local",
    "/var",
];
#[cfg(windows)]
const SYSTEM_DIRS: &[&str] = &[
    r"C:\Windows",
    r"C:\Program Files",
    r"C:\Program Files (x86)",
    r"C:\ProgramData",
    r"C:\Users",
];
#[cfg(not(any(target_os = "macos", windows)))]
const SYSTEM_DIRS: &[&str] = &[
    "/bin",
    "/boot",
    "/dev",
    "/etc",
    "/home",
    "/lib",
    "/opt",
    "/proc",
    "/root",
    "/sbin",
    "/sys",
    "/tmp",
    "/usr",
    "/usr/local",
    "/var",
];

/// Max time a provider's native clean command may run before it is killed.
const NATIVE_TIMEOUT: Duration = Duration::from_secs(300);

/// Remove every item in `plan` (Trash by default, permanent if `plan.permanent`).
/// Only ever removes `item.path` of planned artifacts. A dry run touches nothing and
/// reports what would be cleaned.
///
/// When the item's provider (looked up by id in `providers`) has a native clean
/// command, it is preferred for permanent cleans and for paths that do not exist on
/// disk; native commands do not go through the Trash, so a Trash clean of a real path
/// moves it to the Trash instead. If the command fails, the path is removed directly.
pub fn execute(plan: &CleanPlan, providers: &[Box<dyn Provider>]) -> CleanReport {
    let mut report = CleanReport {
        dry_run: plan.dry_run,
        ..CleanReport::default()
    };
    for item in &plan.items {
        // Re-check: a plan may come from outside `plan()` (deserialized, hand-built).
        let result = match protected_reason(&item.path) {
            Some(why) => Err(why.to_string()),
            None if plan.dry_run => Ok(()),
            None => clean_one(item, plan.permanent, providers),
        };
        match result {
            Ok(()) => {
                report.freed_bytes += item.size;
                report.cleaned.push(item.path.clone());
            }
            Err(error) => report.failed.push(CleanFailure {
                path: item.path.clone(),
                error,
            }),
        }
    }
    report
}

fn clean_one(
    item: &Artifact,
    permanent: bool,
    providers: &[Box<dyn Provider>],
) -> Result<(), String> {
    let exists = item.path.symlink_metadata().is_ok();
    let native = providers
        .iter()
        .find(|p| p.id() == item.provider)
        .and_then(|p| p.native_clean_command(item));
    if let Some(cmd) = native.filter(|_| permanent || !exists) {
        let ran = run_with_timeout(&cmd, NATIVE_TIMEOUT);
        if ran.is_ok() || item.path.symlink_metadata().is_err() {
            return ran;
        }
    }
    if !exists {
        return Err("path does not exist".into());
    }
    if permanent {
        remove_permanently(&item.path).map_err(|e| e.to_string())
    } else {
        trash_context()
            .delete(&item.path)
            .map_err(|e| e.to_string())
    }
}

fn trash_context() -> trash::TrashContext {
    #[allow(unused_mut)]
    let mut ctx = trash::TrashContext::default();
    // The Finder method needs Automation permission and can hang on a prompt.
    #[cfg(target_os = "macos")]
    trash::macos::TrashContextExtMacos::set_delete_method(
        &mut ctx,
        trash::macos::DeleteMethod::NsFileManager,
    );
    ctx
}

/// Delete `path` without following links: a symlink or junction is removed itself.
fn remove_permanently(path: &Path) -> std::io::Result<()> {
    let path = long_path(path);
    let ft = std::fs::symlink_metadata(&path)?.file_type();
    if ft.is_symlink() {
        // Directory symlinks and junctions on Windows need remove_dir.
        std::fs::remove_file(&path).or_else(|_| std::fs::remove_dir(&path))
    } else if ft.is_dir() {
        remove_dir_all::remove_dir_all(&path)
    } else {
        std::fs::remove_file(&path)
    }
}

/// Windows: prefix with `\\?\` so paths over 260 chars (deep node_modules) work.
#[cfg(windows)]
fn long_path(path: &Path) -> PathBuf {
    let s = path.as_os_str().to_string_lossy();
    if s.starts_with(r"\\?\") {
        path.to_path_buf()
    } else if let Some(unc) = s.strip_prefix(r"\\") {
        PathBuf::from(format!(r"\\?\UNC\{unc}"))
    } else {
        PathBuf::from(format!(r"\\?\{s}"))
    }
}

#[cfg(not(windows))]
fn long_path(path: &Path) -> PathBuf {
    path.to_path_buf()
}

fn run_with_timeout(cmd: &CleanCommand, timeout: Duration) -> Result<(), String> {
    let mut child = Command::new(&cmd.program)
        .args(&cmd.args)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .map_err(|e| format!("{}: {e}", cmd.program))?;
    let start = Instant::now();
    loop {
        match child.try_wait().map_err(|e| e.to_string())? {
            Some(status) if status.success() => return Ok(()),
            Some(status) => return Err(format!("{} exited with {status}", cmd.program)),
            None if start.elapsed() >= timeout => {
                let _ = child.kill();
                let _ = child.wait();
                return Err(format!(
                    "{} timed out after {}s",
                    cmd.program,
                    timeout.as_secs()
                ));
            }
            None => std::thread::sleep(Duration::from_millis(50)),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{ArtifactKind, Scope};

    fn art(path: impl Into<PathBuf>, size: u64) -> Artifact {
        Artifact {
            provider: "npm".into(),
            name: "x".into(),
            version: None,
            path: path.into(),
            scope: Scope::Cache,
            kind: ArtifactKind::Cache,
            size,
            last_used: None,
            stale: false,
        }
    }

    /// An absolute path on every OS (`/x/a` is not absolute on Windows). Never touched.
    fn abs(rel: &str) -> PathBuf {
        std::env::temp_dir().join("vixist-test-x").join(rel)
    }

    fn opts(dry_run: bool, permanent: bool) -> CleanOpts {
        CleanOpts { dry_run, permanent }
    }

    /// A temp project with a `node_modules` dir holding one file.
    fn fixture() -> (tempfile::TempDir, PathBuf) {
        let dir = tempfile::tempdir().unwrap();
        let nm = dir.path().join("node_modules");
        std::fs::create_dir_all(nm.join("pkg")).unwrap();
        std::fs::write(nm.join("pkg/index.js"), "x").unwrap();
        (dir, nm)
    }

    #[test]
    fn plan_dedupes_and_sums() {
        let p = plan(
            &[art(abs("a"), 1), art(abs("b"), 2), art(abs("a"), 1)],
            &opts(true, false),
        );
        assert_eq!(p.total_bytes, 3);
        assert_eq!(p.items.len(), 2);
        assert!(p.dry_run && p.refused.is_empty());
    }

    #[test]
    fn plan_refuses_protected_paths() {
        let mut bad = vec![
            art("/", 1),
            art("relative/node_modules", 1),
            art("/x/../y", 1),
        ];
        if let Some(home) = dirs::home_dir() {
            bad.push(art(&home, 1));
            bad.push(art(home.parent().unwrap(), 1));
        }
        if let Some(d) = dirs::document_dir() {
            bad.push(art(d, 1));
        }
        bad.push(art(SYSTEM_DIRS[0], 1));
        let p = plan(&bad, &opts(false, true));
        assert!(p.items.is_empty());
        assert_eq!(p.refused.len(), bad.len());
        assert_eq!(p.total_bytes, 0);
    }

    #[test]
    fn plan_paths_refuses_unknown_paths() {
        let known = [art(abs("a/node_modules"), 5)];
        let p = plan_paths(
            &[abs("a/node_modules"), abs("a")],
            &known,
            &opts(true, false),
        );
        assert_eq!(p.items, known);
        assert_eq!(p.refused.len(), 1);
        assert_eq!(p.refused[0].path, abs("a"));
    }

    #[test]
    fn dry_run_touches_nothing() {
        let (_dir, nm) = fixture();
        let p = plan(&[art(&nm, 7)], &opts(true, true));
        let r = execute(&p, &[]);
        assert!(r.dry_run);
        assert_eq!(r.cleaned, std::slice::from_ref(&nm));
        assert_eq!(r.freed_bytes, 7);
        assert!(nm.join("pkg/index.js").exists());
    }

    #[test]
    fn permanent_delete_removes_only_the_artifact() {
        let (dir, nm) = fixture();
        std::fs::write(dir.path().join("package.json"), "{}").unwrap();
        let r = execute(&plan(&[art(&nm, 7)], &opts(false, true)), &[]);
        assert_eq!(r.cleaned, std::slice::from_ref(&nm));
        assert!(r.failed.is_empty());
        assert!(!nm.exists());
        assert!(dir.path().join("package.json").exists());
    }

    #[cfg(unix)]
    #[test]
    fn permanent_delete_does_not_follow_symlinks() {
        let (dir, nm) = fixture();
        let link = dir.path().join("link");
        std::os::unix::fs::symlink(&nm, &link).unwrap();
        let r = execute(&plan(&[art(&link, 0)], &opts(false, true)), &[]);
        assert!(r.failed.is_empty(), "{:?}", r.failed);
        assert!(link.symlink_metadata().is_err());
        assert!(nm.join("pkg/index.js").exists());
    }

    #[test]
    fn missing_path_reports_failure() {
        let dir = tempfile::tempdir().unwrap();
        let r = execute(
            &plan(&[art(dir.path().join("gone"), 1)], &opts(false, true)),
            &[],
        );
        assert!(r.cleaned.is_empty());
        assert_eq!(r.failed.len(), 1);
        assert_eq!(r.freed_bytes, 0);
    }

    #[test]
    fn execute_rechecks_hand_built_plans() {
        let p = CleanPlan {
            items: vec![art("/", 1)],
            ..CleanPlan::default()
        };
        let r = execute(&p, &[]);
        assert_eq!(r.failed.len(), 1);
    }

    // Moves a freshly created temp dir into the real Trash / Recycle Bin.
    // Set VIXIST_SKIP_TRASH_TEST=1 on machines without a usable Trash.
    #[test]
    fn trash_moves_temp_dir() {
        if std::env::var_os("VIXIST_SKIP_TRASH_TEST").is_some() {
            return;
        }
        let (_dir, nm) = fixture();
        let r = execute(&plan(&[art(&nm, 1)], &opts(false, false)), &[]);
        assert!(r.failed.is_empty(), "{:?}", r.failed);
        assert!(!nm.exists());
    }

    struct Native(CleanCommand);
    impl Provider for Native {
        fn id(&self) -> &'static str {
            "npm"
        }
        fn display_name(&self) -> &'static str {
            "npm"
        }
        fn native_clean_command(&self, _: &Artifact) -> Option<CleanCommand> {
            Some(self.0.clone())
        }
    }

    #[cfg(unix)]
    #[test]
    fn native_command_is_preferred_for_permanent_clean() {
        let (dir, nm) = fixture();
        let marker = dir.path().join("ran");
        let cmd = CleanCommand {
            program: "sh".into(),
            args: vec![
                "-c".into(),
                format!("touch '{}' && rm -r '{}'", marker.display(), nm.display()),
            ],
        };
        let providers: Vec<Box<dyn Provider>> = vec![Box::new(Native(cmd))];
        let r = execute(&plan(&[art(&nm, 1)], &opts(false, true)), &providers);
        assert!(r.failed.is_empty(), "{:?}", r.failed);
        assert!(marker.exists() && !nm.exists());
    }

    #[test]
    fn failing_native_command_falls_back_to_delete() {
        let (_dir, nm) = fixture();
        let cmd = CleanCommand {
            program: "vixist-no-such-program".into(),
            args: vec![],
        };
        let providers: Vec<Box<dyn Provider>> = vec![Box::new(Native(cmd))];
        let r = execute(&plan(&[art(&nm, 1)], &opts(false, true)), &providers);
        assert!(r.failed.is_empty(), "{:?}", r.failed);
        assert!(!nm.exists());
    }

    #[cfg(unix)]
    #[test]
    fn native_command_times_out() {
        let cmd = CleanCommand {
            program: "sleep".into(),
            args: vec!["5".into()],
        };
        let err = run_with_timeout(&cmd, Duration::from_millis(100)).unwrap_err();
        assert!(err.contains("timed out"));
    }

    #[cfg(windows)]
    #[test]
    fn long_path_prefixes() {
        assert_eq!(long_path(Path::new(r"C:\a")), PathBuf::from(r"\\?\C:\a"));
        assert_eq!(
            long_path(Path::new(r"\\srv\s\a")),
            PathBuf::from(r"\\?\UNC\srv\s\a")
        );
    }
}
