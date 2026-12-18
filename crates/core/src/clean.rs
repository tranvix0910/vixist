//! Safe clean engine (issue #18).

use std::path::{Component, Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

use serde::{Deserialize, Serialize};

use crate::{safety, Artifact, CleanCommand, DirEntryInfo, Provider, Safety, Scope};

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
    /// Planned items rated [`Safety::Review`]: allowed, but the user should look first.
    #[serde(default)]
    pub review_count: u64,
    #[serde(default)]
    pub review_bytes: u64,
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
    /// Files removed (or moved to the Trash). Zero for items cleaned by a native command.
    #[serde(default)]
    pub files: u64,
    pub dry_run: bool,
}

/// Live progress of [`execute_with`]. JSON field names match the app's `CleanProgress`.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct CleanProgress {
    /// Item being cleaned now, 1-based.
    pub item: usize,
    pub items: usize,
    pub path: PathBuf,
    /// Files removed so far across all items.
    pub files: u64,
    /// Bytes freed so far across all items.
    pub freed_bytes: u64,
    pub total_bytes: u64,
}

/// Build a plan for removing `artifacts`. Does not touch the disk.
///
/// Duplicate paths are merged. Paths that must never be removed (root, home or one
/// of its ancestors, well-known user and system folders, relative paths) are moved
/// to [`CleanPlan::refused`], and so are items rated [`Safety::Keep`]. Items rated
/// [`Safety::Review`] are counted in [`CleanPlan::review_count`] and `review_bytes`.
pub fn plan(artifacts: &[Artifact], opts: &CleanOpts) -> CleanPlan {
    let mut out = CleanPlan {
        dry_run: opts.dry_run,
        permanent: opts.permanent,
        ..CleanPlan::default()
    };
    let mut seen = std::collections::HashSet::new();
    for a in artifacts {
        if !seen.insert(&a.path) {
            continue;
        }
        let why = protected_reason(&a.path)
            .filter(|_| !is_pseudo(&a.path))
            .map(String::from)
            .or_else(|| keep_reason(a));
        match why {
            Some(error) => out.refused.push(CleanFailure {
                path: a.path.clone(),
                error,
            }),
            None => {
                out.total_bytes += a.size;
                if a.safety == Safety::Review {
                    out.review_count += 1;
                    out.review_bytes += a.size;
                }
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
    let by_path: std::collections::HashMap<_, _> = known.iter().map(|a| (&a.path, a)).collect();
    for p in paths {
        match by_path.get(p) {
            Some(a) => found.push((*a).clone()),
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

/// Why `a` is rated [`Safety::Keep`], if it is. The built-in rules are re-run so an
/// old cache row or a hand-built artifact cannot skip them.
fn keep_reason(a: &Artifact) -> Option<String> {
    let (level, why) = match a.safety {
        Safety::Keep => (Safety::Keep, a.safety_reason.clone()),
        _ => safety::assess(a, &[]),
    };
    (level == Safety::Keep).then(|| format!("kept: {why}"))
}

/// A pseudo path such as `docker:image/<id>`: the artifact lives outside the
/// filesystem and only a native command can clean it.
fn is_pseudo(path: &Path) -> bool {
    !path.has_root()
        && path
            .to_str()
            .and_then(|s| s.split_once(':'))
            .is_some_and(|(scheme, _)| {
                scheme.len() > 1 && scheme.chars().all(|c| c.is_ascii_alphanumeric())
            })
}

/// Case-folded path for comparisons: APFS and NTFS are case-insensitive by default.
fn fold(path: &Path) -> String {
    let s = path.to_string_lossy();
    if cfg!(any(target_os = "macos", windows)) {
        s.to_lowercase()
    } else {
        s.into_owned()
    }
}

/// Why `path` must never be removed, or `None` when it may be.
fn protected_reason(path: &Path) -> Option<&'static str> {
    if !path.is_absolute() || path.components().any(|c| matches!(c, Component::ParentDir)) {
        return Some("path must be absolute and normalized");
    }
    if path.parent().is_none() {
        return Some("refusing to remove a filesystem root");
    }
    let folded = fold(path);
    if dirs::home_dir().is_some_and(|h| h.ancestors().any(|a| fold(a) == folded)) {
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
    if user_dirs
        .into_iter()
        .flatten()
        .chain(system_dirs())
        .any(|d| fold(&d) == folded)
    {
        return Some("refusing to remove a system or user folder");
    }
    None
}

#[cfg(not(windows))]
fn system_dirs() -> Vec<PathBuf> {
    SYSTEM_DIRS.iter().map(PathBuf::from).collect()
}

/// Windows folders from the environment (any drive), with the usual defaults.
#[cfg(windows)]
fn system_dirs() -> Vec<PathBuf> {
    [
        ("SystemRoot", r"C:\Windows"),
        ("ProgramFiles", r"C:\Program Files"),
        ("ProgramFiles(x86)", r"C:\Program Files (x86)"),
        ("ProgramData", r"C:\ProgramData"),
        ("PUBLIC", r"C:\Users\Public"),
    ]
    .iter()
    .flat_map(|(var, default)| {
        [
            std::env::var_os(var).map(PathBuf::from),
            Some(PathBuf::from(default)),
        ]
    })
    .flatten()
    .chain([PathBuf::from(r"C:\Users")])
    .collect()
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

/// Why `path` is no longer the artifact that was scanned, if it is not.
///
/// A link in an ancestor would redirect the delete elsewhere. Top-level links such as
/// macOS `/var -> /private/var` are allowed: creating one needs admin rights.
fn moved_reason(item: &Artifact, providers: &[Box<dyn Provider>]) -> Option<String> {
    let linked = item
        .path
        .ancestors()
        .skip(1)
        .filter(|a| a.parent().and_then(Path::parent).is_some())
        .find(|a| std::fs::symlink_metadata(a).is_ok_and(|m| m.file_type().is_symlink()));
    if let Some(a) = linked {
        return Some(format!("{} is a link, refusing to follow it", a.display()));
    }
    let Scope::Project(dir) = &item.scope else {
        return None;
    };
    // The scan cache can be old: the provider must still detect this exact dir.
    let entries: Vec<DirEntryInfo> = std::fs::read_dir(dir)
        .into_iter()
        .flatten()
        .flatten()
        .map(|e| DirEntryInfo {
            name: e.file_name().to_string_lossy().into_owned(),
            is_dir: e.file_type().is_ok_and(|t| t.is_dir()),
        })
        .collect();
    let still = providers
        .iter()
        .filter(|p| p.id() == item.provider)
        .filter_map(|p| p.detect_project(dir, &entries))
        .flatten()
        .any(|h| h.path == item.path);
    (!still).then(|| "no longer detected as an artifact, rescan first".into())
}

/// Max time a provider's native clean command may run before it is killed.
const NATIVE_TIMEOUT: Duration = Duration::from_secs(300);

/// Remove every item in `plan` (Trash by default, permanent if `plan.permanent`).
/// Only ever removes `item.path` of planned artifacts. A dry run touches nothing and
/// reports what would be cleaned.
///
/// Each item is re-checked first: still not protected, no link in its ancestors, and
/// for project artifacts still detected by its provider (looked up by id in `providers`).
///
/// Global packages and toolchains with a native command (`brew uninstall`, ...) are
/// only ever removed by it, so the package manager's own checks apply; if it fails the
/// item fails. Caches prefer their native command for permanent cleans and fall back to
/// deleting the dir. Pseudo paths (`docker:...`) need a native command.
pub fn execute(plan: &CleanPlan, providers: &[Box<dyn Provider>]) -> CleanReport {
    execute_with(plan, providers, &mut |_| {})
}

/// [`execute`] that reports progress: once when each item starts, then every few
/// hundred files while a permanent delete walks a folder, and once when it ends.
pub fn execute_with(
    plan: &CleanPlan,
    providers: &[Box<dyn Provider>],
    on_progress: &mut dyn FnMut(&CleanProgress),
) -> CleanReport {
    let mut report = CleanReport {
        dry_run: plan.dry_run,
        ..CleanReport::default()
    };
    let mut prog = CleanProgress {
        items: plan.items.len(),
        total_bytes: plan.total_bytes,
        ..CleanProgress::default()
    };
    for (i, item) in plan.items.iter().enumerate() {
        prog.item = i + 1;
        prog.path = item.path.clone();
        on_progress(&prog);
        let native = providers
            .iter()
            .find(|p| p.id() == item.provider)
            .and_then(|p| p.native_clean_command(item));
        let (base_files, base_bytes) = (prog.files, prog.freed_bytes);
        let result = check(item, native.as_ref(), providers).and_then(|()| {
            if plan.dry_run {
                Ok((item.size, 0))
            } else {
                clean_one(
                    item,
                    native.as_ref(),
                    plan.permanent,
                    &mut |files, bytes| {
                        prog.files = base_files + files;
                        prog.freed_bytes = base_bytes + bytes;
                        on_progress(&prog);
                    },
                )
            }
        });
        match result {
            Ok((freed, files)) => {
                report.freed_bytes += freed;
                report.files += files;
                report.cleaned.push(item.path.clone());
                prog.files = report.files;
                prog.freed_bytes = report.freed_bytes;
            }
            Err(error) => {
                // A permanent delete can stop partway (a program wrote into the folder):
                // what it already removed is freed, so count it.
                report.freed_bytes += prog.freed_bytes - base_bytes;
                report.files += prog.files - base_files;
                report.failed.push(CleanFailure {
                    path: item.path.clone(),
                    error,
                });
            }
        }
    }
    prog.files = report.files;
    prog.freed_bytes = report.freed_bytes;
    on_progress(&prog);
    report
}

/// Re-check: a plan may be old, deserialized or hand-built.
fn check(
    item: &Artifact,
    native: Option<&CleanCommand>,
    providers: &[Box<dyn Provider>],
) -> Result<(), String> {
    if let Some(why) = keep_reason(item) {
        return Err(why);
    }
    if is_pseudo(&item.path) {
        return match native {
            Some(_) => Ok(()),
            None => Err("no native clean command for this item".into()),
        };
    }
    if let Some(why) = protected_reason(&item.path) {
        return Err(why.into());
    }
    match moved_reason(item, providers) {
        Some(why) => Err(why),
        None => Ok(()),
    }
}

/// Clean one checked item; returns (bytes freed, files removed). `tick(files, bytes)`
/// reports a permanent delete's running totals for this item.
fn clean_one(
    item: &Artifact,
    native: Option<&CleanCommand>,
    permanent: bool,
    tick: &mut dyn FnMut(u64, u64),
) -> Result<(u64, u64), String> {
    if is_pseudo(&item.path) {
        // shortcut: trusts the size the daemon reported; re-query docker if prune leaves much behind.
        return native
            .map_or(Err("no native clean command".into()), |c| {
                run_with_timeout(c, NATIVE_TIMEOUT)
            })
            .map(|()| (item.size, 0));
    }
    let exists = item.path.symlink_metadata().is_ok();
    let uninstall = item.scope == Scope::Global;
    if let Some(cmd) = native.filter(|_| uninstall || permanent || !exists) {
        let ran = run_with_timeout(cmd, NATIVE_TIMEOUT);
        let left = crate::size::dir_size(&item.path).bytes;
        if ran.is_ok() || uninstall || left == 0 {
            // pnpm store prune, brew cleanup ... may remove only part of the dir.
            return ran.map(|()| (item.size.saturating_sub(left), 0));
        }
    }
    if !exists {
        return Err("path does not exist".into());
    }
    if permanent {
        let mut n = Counter::new(tick);
        let done = remove_permanently(&item.path, &mut n);
        // Report the exact totals, also when the delete stopped partway.
        (n.tick)(n.files, n.bytes);
        done.map_err(|e| explain(&e.to_string()))?;
        Ok((item.size, n.files))
    } else {
        // The Trash moves the folder in one call, so count its files first.
        let files = crate::size::dir_size(&item.path).files;
        trash_context()
            .delete(&item.path)
            .map_err(|e| explain(&e.to_string()))?;
        tick(files, item.size);
        Ok((item.size, files))
    }
}

/// Running file and byte totals for a permanent delete, reported every 256 files.
struct Counter<'a> {
    files: u64,
    bytes: u64,
    tick: &'a mut dyn FnMut(u64, u64),
}

impl<'a> Counter<'a> {
    fn new(tick: &'a mut dyn FnMut(u64, u64)) -> Self {
        Self {
            files: 0,
            bytes: 0,
            tick,
        }
    }

    fn file(&mut self, bytes: u64) {
        self.files += 1;
        self.bytes += bytes;
        if self.files.is_multiple_of(256) {
            (self.tick)(self.files, self.bytes);
        }
    }
}

/// Add what to do next to the errors users hit most when cleaning.
fn explain(err: &str) -> String {
    let hint = if err.contains("(os error 66)")
        || err.contains("(os error 39)")
        || err.contains("(os error 145)")
    {
        "a program added files while it was being removed (for example a running uv, npm or IDE); most of it is gone, close that program and clean again"
    } else if err.contains("(os error 32)") {
        "a program is using files in this folder; close it and try again"
    } else if err.contains("(os error 5)") {
        "a program may be using files in this folder, or it needs administrator rights; close programs that use it and try again"
    } else {
        return err.to_string();
    };
    format!("{err}: {hint}")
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
/// Walks the tree file by file so `n` can report progress on huge folders.
fn remove_permanently(path: &Path, n: &mut Counter) -> std::io::Result<()> {
    let path = long_path(path);
    let meta = std::fs::symlink_metadata(&path)?;
    let ft = meta.file_type();
    if ft.is_symlink() {
        // Directory symlinks and junctions on Windows need remove_dir.
        std::fs::remove_file(&path).or_else(|_| std::fs::remove_dir(&path))?;
        n.file(0);
        Ok(())
    } else if ft.is_dir() {
        for e in std::fs::read_dir(&path)? {
            remove_permanently(&e?.path(), n)?;
        }
        // Read-only folders (some caches) need their flag cleared before removal.
        std::fs::remove_dir(&path).or_else(|_| remove_dir_all::remove_dir_all(&path))
    } else {
        remove_file_forced(&path)?;
        n.file(meta.len());
        Ok(())
    }
}

/// Remove a file, clearing the read-only flag if needed (Windows refuses otherwise).
fn remove_file_forced(path: &Path) -> std::io::Result<()> {
    std::fs::remove_file(path).or_else(|e| {
        let mut perm = std::fs::symlink_metadata(path)?.permissions();
        if !perm.readonly() {
            return Err(e);
        }
        #[allow(clippy::permissions_set_readonly_false)]
        perm.set_readonly(false);
        std::fs::set_permissions(path, perm)?;
        std::fs::remove_file(path)
    })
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
    let mut child = crate::job::no_window(&mut Command::new(&cmd.program))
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
    use crate::{ArtifactKind, ProjectHit};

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
            safety: Default::default(),
            safety_reason: String::new(),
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
    fn permanent_clean_counts_files_and_reports_progress() {
        let dir = tempfile::tempdir().unwrap();
        let nm = dir.path().join("node_modules");
        for i in 0..600 {
            let f = nm.join(format!("pkg{}", i % 7)).join(format!("f{i}.js"));
            std::fs::create_dir_all(f.parent().unwrap()).unwrap();
            std::fs::write(f, "x").unwrap();
        }
        let p = plan(&[art(&nm, 600)], &opts(false, true));
        let mut seen = Vec::new();
        let r = execute_with(&p, &[], &mut |pr| seen.push(pr.clone()));
        assert!(r.failed.is_empty(), "{:?}", r.failed);
        assert_eq!(r.files, 600);
        assert!(!nm.exists());
        // Start of the item, two ticks at 256 and 512 files, then the final totals.
        assert_eq!(
            seen.first().map(|s| (s.item, s.items, s.files)),
            Some((1, 1, 0))
        );
        assert!(seen.iter().any(|s| s.files == 256));
        assert_eq!(
            seen.last().map(|s| (s.files, s.freed_bytes)),
            Some((600, 600))
        );
        assert!(seen.windows(2).all(|w| w[0].files <= w[1].files));
    }

    #[test]
    #[cfg(unix)]
    fn partial_permanent_delete_counts_what_was_removed() {
        use std::os::unix::fs::PermissionsExt;
        let dir = tempfile::tempdir().unwrap();
        let nm = dir.path().join("node_modules");
        std::fs::create_dir_all(&nm).unwrap();
        for i in 0..10 {
            std::fs::write(nm.join(format!("f{i}")), "xx").unwrap();
        }
        // A read-only folder lets its own files go but not its child dir, so the
        // delete stops after removing the files, like a program writing into it.
        let sub = nm.join("sub");
        std::fs::create_dir_all(sub.join("held")).unwrap();
        std::fs::write(sub.join("held/x"), "x").unwrap();
        std::fs::set_permissions(&sub, std::fs::Permissions::from_mode(0o500)).unwrap();
        let r = execute(&plan(&[art(&nm, 21)], &opts(false, true)), &[]);
        std::fs::set_permissions(&sub, std::fs::Permissions::from_mode(0o700)).unwrap();
        assert_eq!(r.failed.len(), 1, "{:?}", r.failed);
        // read_dir order is unspecified, so how much went before the error varies.
        // What was removed must be counted, not dropped as before.
        assert!(r.files > 0 && r.freed_bytes > 0, "nothing counted");
        assert!(r.freed_bytes <= 21, "{} bytes", r.freed_bytes);
        assert!(nm.exists());
    }

    #[test]
    fn explains_directory_not_empty() {
        assert!(explain("Directory not empty (os error 66)").contains("close that program"));
    }

    #[test]
    fn permanent_clean_removes_read_only_files() {
        let (_dir, nm) = fixture();
        let f = nm.join("pkg/index.js");
        let mut perm = std::fs::metadata(&f).unwrap().permissions();
        perm.set_readonly(true);
        std::fs::set_permissions(&f, perm).unwrap();
        let r = execute(&plan(&[art(&nm, 1)], &opts(false, true)), &[]);
        assert!(r.failed.is_empty(), "{:?}", r.failed);
        assert_eq!(r.files, 1);
        assert!(!nm.exists());
    }

    #[test]
    fn dry_run_reports_no_files() {
        let (_dir, nm) = fixture();
        let r = execute(&plan(&[art(&nm, 1)], &opts(true, true)), &[]);
        assert_eq!((r.cleaned.len(), r.files), (1, 0));
        assert!(nm.exists());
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
        bad.push(art(&system_dirs()[0], 1));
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
    fn explains_windows_access_errors() {
        assert!(explain("Access is denied. (os error 5)").contains("close programs"));
        assert!(explain("in use (os error 32)").contains("close it"));
        assert_eq!(explain("path does not exist"), "path does not exist");
    }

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

    #[test]
    fn failing_uninstall_never_falls_back_to_delete() {
        let (_dir, nm) = fixture();
        let cmd = CleanCommand {
            program: "vixist-no-such-program".into(),
            args: vec![],
        };
        let providers: Vec<Box<dyn Provider>> = vec![Box::new(Native(cmd))];
        let mut a = art(&nm, 1);
        a.scope = Scope::Global;
        for permanent in [true, false] {
            let r = execute(
                &plan(std::slice::from_ref(&a), &opts(false, permanent)),
                &providers,
            );
            assert_eq!(r.failed.len(), 1);
            assert!(nm.join("pkg/index.js").exists());
        }
    }

    #[cfg(unix)]
    #[test]
    fn partial_native_clean_reports_only_what_was_freed() {
        let (_dir, nm) = fixture();
        let cmd = CleanCommand {
            program: "true".into(),
            args: vec![],
        };
        let providers: Vec<Box<dyn Provider>> = vec![Box::new(Native(cmd))];
        let size = crate::size::dir_size(&nm).bytes;
        let r = execute(&plan(&[art(&nm, size)], &opts(false, true)), &providers);
        assert!(r.failed.is_empty(), "{:?}", r.failed);
        assert_eq!(r.freed_bytes, 0);
        assert!(nm.exists());
    }

    #[test]
    fn pseudo_paths_need_a_native_command() {
        let mut a = art("docker:image/sha256:abc", 9);
        a.provider = "docker".into();
        let p = plan(&[a.clone()], &opts(false, true));
        assert_eq!(p.items.len(), 1, "{:?}", p.refused);
        // No provider for it: fails instead of touching the filesystem.
        let r = execute(&p, &[]);
        assert_eq!(r.failed.len(), 1);
        assert!(!is_pseudo(Path::new("/x:y")) && !is_pseudo(Path::new("C:x")));
    }

    #[cfg(unix)]
    #[test]
    fn pseudo_path_runs_native_command() {
        let cmd = CleanCommand {
            program: "true".into(),
            args: vec![],
        };
        let providers: Vec<Box<dyn Provider>> = vec![Box::new(Native(cmd))];
        let r = execute(
            &plan(&[art("docker:build-cache", 9)], &opts(false, true)),
            &providers,
        );
        assert!(r.failed.is_empty(), "{:?}", r.failed);
        assert_eq!(r.freed_bytes, 9);
    }

    /// Detects `node_modules` next to `package.json`.
    struct Detect;
    impl Provider for Detect {
        fn id(&self) -> &'static str {
            "npm"
        }
        fn display_name(&self) -> &'static str {
            "npm"
        }
        fn detect_project(&self, dir: &Path, e: &[DirEntryInfo]) -> Option<Vec<ProjectHit>> {
            e.iter().any(|e| e.name == "package.json").then(|| {
                vec![ProjectHit {
                    path: dir.join("node_modules"),
                    name: "node_modules".into(),
                    kind: crate::ArtifactKind::Dependencies,
                    version: None,
                }]
            })
        }
    }

    fn project_art(dir: &Path) -> Artifact {
        let mut a = art(dir.join("node_modules"), 1);
        a.scope = Scope::Project(dir.to_path_buf());
        a
    }

    #[test]
    fn stale_project_artifact_is_refused() {
        let (dir, nm) = fixture();
        let providers: Vec<Box<dyn Provider>> = vec![Box::new(Detect)];
        // No package.json: the folder is no longer a detected artifact.
        let a = project_art(dir.path());
        let r = execute(
            &plan(std::slice::from_ref(&a), &opts(false, true)),
            &providers,
        );
        assert_eq!(r.failed.len(), 1);
        assert!(nm.join("pkg/index.js").exists());

        std::fs::write(dir.path().join("package.json"), "{}").unwrap();
        let r = execute(&plan(&[a], &opts(false, true)), &providers);
        assert!(r.failed.is_empty(), "{:?}", r.failed);
        assert!(!nm.exists());
    }

    #[cfg(unix)]
    #[test]
    fn symlinked_ancestor_is_refused() {
        let tmp = tempfile::tempdir().unwrap();
        let other = tmp.path().join("other");
        std::fs::create_dir_all(other.join("node_modules")).unwrap();
        std::fs::write(other.join("node_modules/keep"), "x").unwrap();
        std::fs::write(other.join("package.json"), "{}").unwrap();
        let proj = tmp.path().join("proj");
        std::os::unix::fs::symlink(&other, &proj).unwrap();
        let providers: Vec<Box<dyn Provider>> = vec![Box::new(Detect)];
        let r = execute(&plan(&[project_art(&proj)], &opts(false, true)), &providers);
        assert_eq!(r.failed.len(), 1);
        assert!(other.join("node_modules/keep").exists());
    }

    #[cfg(any(target_os = "macos", windows))]
    #[test]
    fn protected_check_ignores_case() {
        let home = dirs::home_dir().unwrap();
        let lower = PathBuf::from(home.to_string_lossy().to_lowercase());
        let upper = PathBuf::from(home.to_string_lossy().to_uppercase());
        assert!(protected_reason(&lower).is_some());
        assert!(protected_reason(&upper).is_some());
        #[cfg(target_os = "macos")]
        assert!(protected_reason(Path::new("/users")).is_some());
        #[cfg(windows)]
        assert!(protected_reason(Path::new(r"C:\WINDOWS")).is_some());
    }

    #[test]
    fn plan_refuses_keep_and_counts_review() {
        let mut keep = art(abs("a"), 5);
        keep.safety = Safety::Keep;
        keep.safety_reason = "Docker volume holds container data".into();
        let mut review = art(abs("b"), 3);
        review.safety = Safety::Review;
        let mut safe = art(abs("c"), 2);
        safe.safety = Safety::Safe;
        let p = plan(&[keep, review, safe], &opts(true, false));
        assert_eq!(p.items.len(), 2);
        assert_eq!((p.review_count, p.review_bytes, p.total_bytes), (1, 3, 5));
        assert_eq!(p.refused.len(), 1);
        assert_eq!(
            p.refused[0].error,
            "kept: Docker volume holds container data"
        );
    }

    #[test]
    fn keep_is_refused_even_when_rated_safe_or_hand_built() {
        // An old cache row or a forged plan cannot skip the built-in rules.
        let (dir, _) = fixture();
        let nm = dir.path().join("My Backup/app/node_modules");
        std::fs::create_dir_all(&nm).unwrap();
        let mut a = art(&nm, 1);
        a.safety = Safety::Safe;
        assert_eq!(plan(&[a.clone()], &opts(false, false)).refused.len(), 1);
        let forged = CleanPlan {
            items: vec![a],
            ..CleanPlan::default()
        };
        let r = execute(&forged, &[]);
        assert!(r.cleaned.is_empty() && nm.exists());
        assert_eq!(r.failed[0].error, "kept: Inside a backup folder");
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
