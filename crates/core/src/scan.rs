//! Parallel directory walker (issue #5).
//!
//! Recursive `rayon::scope` instead of jwalk: jwalk's `process_read_dir` callback must
//! be `'static`, so it cannot borrow the providers, and its busy-pool check can abort a
//! walk while sizing jobs share the pool.

use std::collections::{HashMap, HashSet};
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering::Relaxed};
use std::sync::mpsc::Sender;
use std::sync::Mutex;
use std::time::{Instant, SystemTime};

use serde::{Deserialize, Serialize};

use rayon::prelude::*;

use crate::{safety, size, Artifact, DirEntryInfo, Error, ProjectHit, Provider, Scope};

/// Scan options.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct ScanOpts {
    /// Directory names or absolute paths to skip (from [`crate::settings::Settings::ignore`]).
    pub ignore: Vec<String>,
    /// Globs that force `Keep` (from [`crate::settings::Settings::protected_paths`]).
    pub protected_paths: Vec<String>,
    /// Sizes from the last scan, by artifact path, with the artifact root's mtime then.
    /// An artifact whose root mtime is unchanged reuses its size instead of being walked
    /// again; walking node_modules and target/ is nearly all of a scan's time.
    /// shortcut: a change deep inside an artifact (not touching its root dir) keeps the
    /// old size until the root changes; `vx scan --no-cache` re-measures everything.
    #[serde(skip)]
    pub known_sizes: HashMap<PathBuf, (u64, SystemTime)>,
}

/// Streamed while scanning. JSON: `{"type":"found", ...artifact}`, `{"type":"progress",
/// "dirs_seen":1,"bytes":2}`, `{"type":"done", ...summary}`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum ScanEvent {
    Found(Artifact),
    Progress { dirs_seen: u64, bytes: u64 },
    Done(ScanSummary),
}

/// Totals for a finished scan.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct ScanSummary {
    pub artifacts: u64,
    pub bytes: u64,
    pub dirs_seen: u64,
    pub elapsed_ms: u64,
    /// Directories that could not be read (permission denied, ...).
    pub errors: u64,
}

/// Directory names never descended into, wherever they are.
const DEFAULT_IGNORE_NAMES: &[&str] = &[
    ".git",
    ".Trash",
    "$RECYCLE.BIN",
    "System Volume Information",
];

/// Absolute system directories never descended into.
#[cfg(target_os = "macos")]
fn default_ignore_paths() -> Vec<PathBuf> {
    [
        "/System", "/Library", "/private", "/dev", "/Volumes", "/cores",
    ]
    .map(PathBuf::from)
    .to_vec()
}

#[cfg(all(unix, not(target_os = "macos")))]
fn default_ignore_paths() -> Vec<PathBuf> {
    ["/proc", "/sys", "/dev", "/run"]
        .map(PathBuf::from)
        .to_vec()
}

#[cfg(windows)]
fn default_ignore_paths() -> Vec<PathBuf> {
    vec![std::env::var_os("SystemRoot").map_or_else(|| PathBuf::from(r"C:\Windows"), PathBuf::from)]
}

#[cfg(windows)]
fn same_path(a: &Path, b: &Path) -> bool {
    // NTFS paths are case-insensitive: SystemRoot is often `C:\WINDOWS`.
    a.as_os_str().eq_ignore_ascii_case(b.as_os_str())
}

#[cfg(not(windows))]
fn same_path(a: &Path, b: &Path) -> bool {
    a == b
}

/// Walk `roots` in parallel, ask every provider to detect projects at each directory,
/// size each hit, and send [`ScanEvent`]s to `tx` (ending with [`ScanEvent::Done`]).
/// Never follows symlinks or junctions. Send errors (receiver dropped) are ignored.
///
/// Ignore entries without a path separator match directory names anywhere; others
/// match absolute paths. Every provider's [`Provider::global_locations`] and the OS
/// cache and app data dirs are skipped too. Roots themselves are always scanned.
pub fn scan(
    roots: &[PathBuf],
    providers: &[Box<dyn Provider>],
    opts: &ScanOpts,
    tx: &Sender<ScanEvent>,
) -> ScanSummary {
    let start = Instant::now();
    let mut ignore_paths = default_ignore_paths();
    // Caches hold unpacked packages and venvs that look like projects; they are
    // reported once, by list_global.
    ignore_paths.extend(providers.iter().flat_map(|p| p.global_locations()));
    ignore_paths.extend([dirs::cache_dir(), dirs::data_dir()].into_iter().flatten());
    let mut ignore_names: HashSet<String> =
        DEFAULT_IGNORE_NAMES.iter().map(|s| s.to_string()).collect();
    for i in &opts.ignore {
        if i.contains('/') || i.contains(std::path::MAIN_SEPARATOR) {
            ignore_paths.push(PathBuf::from(i));
        } else {
            ignore_names.insert(i.clone());
        }
    }
    let w = Walker {
        providers,
        ignore_names,
        ignore_paths,
        tx,
        protected: &opts.protected_paths,
        known_sizes: &opts.known_sizes,
        hits: Mutex::default(),
        artifacts: AtomicU64::new(0),
        bytes: AtomicU64::new(0),
        dirs_seen: AtomicU64::new(0),
        errors: AtomicU64::new(0),
    };
    rayon::scope(|s| {
        for root in roots {
            // A symlinked root is not followed either.
            match fs::symlink_metadata(root) {
                Ok(m) if m.is_dir() => {
                    let (w, dev) = (&w, device(&m));
                    s.spawn(move |s| w.visit(s, root.clone(), dev))
                }
                Ok(_) => {}
                Err(_) => {
                    w.errors.fetch_add(1, Relaxed);
                }
            }
        }
    });
    let summary = ScanSummary {
        artifacts: w.artifacts.into_inner(),
        bytes: w.bytes.into_inner(),
        dirs_seen: w.dirs_seen.into_inner(),
        elapsed_ms: start.elapsed().as_millis() as u64,
        errors: w.errors.into_inner(),
    };
    let _ = tx.send(ScanEvent::Done(summary.clone()));
    summary
}

/// Filesystem id of `m` on unix; None elsewhere (Windows drive letters are separate roots).
#[cfg(unix)]
fn device(m: &fs::Metadata) -> Option<u64> {
    use std::os::unix::fs::MetadataExt;
    Some(m.dev())
}

#[cfg(not(unix))]
fn device(_m: &fs::Metadata) -> Option<u64> {
    None
}

/// True when `dir` is a mount point of another filesystem than the walk's root.
fn other_device(dir: &Path, dev: Option<u64>) -> bool {
    let Some(dev) = dev else { return false };
    fs::symlink_metadata(dir).is_ok_and(|m| device(&m) != Some(dev))
}

struct Walker<'a> {
    providers: &'a [Box<dyn Provider>],
    ignore_names: HashSet<String>,
    ignore_paths: Vec<PathBuf>,
    tx: &'a Sender<ScanEvent>,
    protected: &'a [String],
    known_sizes: &'a HashMap<PathBuf, (u64, SystemTime)>,
    /// Artifact paths already reported; never reported twice or descended into.
    hits: Mutex<HashSet<PathBuf>>,
    artifacts: AtomicU64,
    bytes: AtomicU64,
    dirs_seen: AtomicU64,
    errors: AtomicU64,
}

impl<'a> Walker<'a> {
    /// `dev` is the root's filesystem: like `find -xdev`, the walk never crosses into
    /// another mount (network shares, container volumes, disk images, Time Machine).
    fn visit<'s>(&'s self, s: &rayon::Scope<'s>, dir: PathBuf, dev: Option<u64>) {
        let Ok(rd) = fs::read_dir(&dir) else {
            self.errors.fetch_add(1, Relaxed);
            return;
        };
        let mut entries = Vec::new();
        let mut subdirs = Vec::new();
        for e in rd {
            let Ok(e) = e else {
                self.errors.fetch_add(1, Relaxed);
                continue;
            };
            // DirEntry::file_type does not follow links; symlinks and junctions are not dirs.
            let is_dir = e.file_type().is_ok_and(|t| t.is_dir());
            let name = e.file_name().to_string_lossy().into_owned();
            if is_dir {
                subdirs.push(e.path());
            }
            entries.push(DirEntryInfo { name, is_dir });
        }

        for p in self.providers {
            for hit in p.detect_project(&dir, &entries).unwrap_or_default() {
                if !hit.path.starts_with(&dir) || !self.lock_hits().insert(hit.path.clone()) {
                    continue;
                }
                let (provider, project) = (p.id(), dir.clone());
                s.spawn(move |_| self.report(provider, project, hit));
            }
        }

        let seen = self.dirs_seen.fetch_add(1, Relaxed) + 1;
        if seen.is_multiple_of(256) {
            let bytes = self.bytes.load(Relaxed);
            let _ = self.tx.send(ScanEvent::Progress {
                dirs_seen: seen,
                bytes,
            });
        }

        for sub in subdirs {
            if self.skip(&sub) || other_device(&sub, dev) {
                continue;
            }
            s.spawn(move |s| self.visit(s, sub, dev));
        }
    }

    fn skip(&self, dir: &Path) -> bool {
        dir.file_name()
            .is_some_and(|n| self.ignore_names.contains(n.to_string_lossy().as_ref()))
            || self.ignore_paths.iter().any(|p| same_path(p, dir))
            || self.lock_hits().contains(dir)
    }

    fn report(&self, provider: &str, project: PathBuf, hit: ProjectHit) {
        let last_used = fs::symlink_metadata(&hit.path)
            .and_then(|m| m.modified())
            .ok();
        let size = match (self.known_sizes.get(&hit.path), last_used) {
            (Some(&(size, then)), Some(now)) if then == now => size,
            _ => size::dir_size(&hit.path).bytes,
        };
        self.artifacts.fetch_add(1, Relaxed);
        self.bytes.fetch_add(size, Relaxed);
        let mut a = Artifact {
            provider: provider.to_string(),
            name: hit.name,
            version: hit.version,
            path: hit.path,
            scope: Scope::Project(project),
            kind: hit.kind,
            size,
            last_used,
            stale: false,
            safety: Default::default(),
            safety_reason: String::new(),
        };
        safety::rate(std::slice::from_mut(&mut a), self.protected);
        let _ = self.tx.send(ScanEvent::Found(a));
    }

    fn lock_hits(&self) -> std::sync::MutexGuard<'_, HashSet<PathBuf>> {
        self.hits.lock().unwrap_or_else(|e| e.into_inner())
    }
}

/// Run every provider's [`Provider::list_global`] in parallel and rate the results
/// ([`safety::rate`] with the `protected` globs).
/// Returns all artifacts found plus the errors of providers that failed.
pub fn list_global(
    providers: &[Box<dyn Provider>],
    protected: &[String],
) -> (Vec<Artifact>, Vec<Error>) {
    let results: Vec<_> = providers.par_iter().map(|p| p.list_global()).collect();
    let mut artifacts = Vec::new();
    let mut errors = Vec::new();
    for r in results {
        match r {
            Ok(mut a) => artifacts.append(&mut a),
            Err(e) => errors.push(e),
        }
    }
    safety::rate(&mut artifacts, protected);
    (artifacts, errors)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ArtifactKind;
    use std::sync::mpsc;

    /// Reports `node_modules` next to a `package.json`.
    struct Node;
    impl Provider for Node {
        fn id(&self) -> &'static str {
            "node"
        }
        fn display_name(&self) -> &'static str {
            "Node"
        }
        fn detect_project(&self, dir: &Path, entries: &[DirEntryInfo]) -> Option<Vec<ProjectHit>> {
            let has = |n: &str, d: bool| entries.iter().any(|e| e.name == n && e.is_dir == d);
            (has("package.json", false) && has("node_modules", true)).then(|| {
                vec![ProjectHit {
                    path: dir.join("node_modules"),
                    name: "node_modules".into(),
                    kind: ArtifactKind::Dependencies,
                    version: None,
                }]
            })
        }
    }

    fn write(path: &Path) {
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(path, vec![b'x'; 5000]).unwrap();
    }

    fn project(dir: &Path) {
        write(&dir.join("package.json"));
        write(&dir.join("node_modules/dep/index.js"));
    }

    fn run(roots: &[PathBuf], ignore: Vec<String>) -> (Vec<Artifact>, ScanSummary) {
        let providers: Vec<Box<dyn Provider>> = vec![Box::new(Node)];
        let (tx, rx) = mpsc::channel();
        let summary = scan(
            roots,
            &providers,
            &ScanOpts {
                ignore,
                ..Default::default()
            },
            &tx,
        );
        drop(tx);
        let events: Vec<_> = rx.iter().collect();
        assert_eq!(events.last(), Some(&ScanEvent::Done(summary.clone())));
        let mut found: Vec<_> = events
            .into_iter()
            .filter_map(|e| match e {
                ScanEvent::Found(a) => Some(a),
                _ => None,
            })
            .collect();
        found.sort_by(|a, b| a.path.cmp(&b.path));
        (found, summary)
    }

    fn run_with_sizes(root: &Path, known: HashMap<PathBuf, (u64, SystemTime)>) -> Vec<Artifact> {
        let providers: Vec<Box<dyn Provider>> = vec![Box::new(Node)];
        let (tx, rx) = mpsc::channel();
        let opts = ScanOpts {
            known_sizes: known,
            ..Default::default()
        };
        scan(&[root.to_path_buf()], &providers, &opts, &tx);
        drop(tx);
        rx.iter()
            .filter_map(|e| match e {
                ScanEvent::Found(a) => Some(a),
                _ => None,
            })
            .collect()
    }

    #[test]
    fn other_device_only_for_a_different_filesystem() {
        let tmp = tempfile::tempdir().unwrap();
        let dev = device(&fs::symlink_metadata(tmp.path()).unwrap());
        assert!(!other_device(tmp.path(), dev));
        assert!(!other_device(tmp.path(), None));
        #[cfg(unix)]
        assert!(other_device(tmp.path(), dev.map(|d| d.wrapping_add(1))));
    }

    #[test]
    fn reuses_cached_size_while_artifact_root_is_unchanged() {
        let tmp = tempfile::tempdir().unwrap();
        let p = tmp.path().join("app");
        project(&p);
        let nm = p.join("node_modules");
        let mtime = fs::symlink_metadata(&nm).unwrap().modified().unwrap();
        // A sentinel size proves the walk was skipped: the real size is never 7.
        let found = run_with_sizes(tmp.path(), HashMap::from([(nm.clone(), (7, mtime))]));
        assert_eq!(found.len(), 1);
        assert_eq!(found[0].size, 7);
    }

    #[test]
    fn remeasures_when_artifact_root_changed() {
        let tmp = tempfile::tempdir().unwrap();
        let p = tmp.path().join("app");
        project(&p);
        let nm = p.join("node_modules");
        let old = SystemTime::UNIX_EPOCH + std::time::Duration::from_secs(1);
        let found = run_with_sizes(tmp.path(), HashMap::from([(nm, (7, old))]));
        assert!(found[0].size > 7, "stale size reused: {}", found[0].size);
    }

    #[test]
    fn finds_nested_projects_and_skips_inside_artifacts() {
        let tmp = tempfile::tempdir().unwrap();
        let root = tmp.path().canonicalize().unwrap();
        project(&root.join("a"));
        project(&root.join("a/packages/b"));
        // Looks like a project but sits inside an artifact: must not be reported.
        project(&root.join("a/node_modules/dep"));
        // .git internals are ignored by default.
        project(&root.join("a/.git/c"));

        let (found, summary) = run(std::slice::from_ref(&root), vec![]);
        let paths: Vec<_> = found.iter().map(|a| a.path.clone()).collect();
        assert_eq!(
            paths,
            vec![
                root.join("a/node_modules"),
                root.join("a/packages/b/node_modules")
            ]
        );
        assert_eq!(found[0].scope, Scope::Project(root.join("a")));
        assert_eq!(found[0].provider, "node");
        assert!(found.iter().all(|a| a.size > 0 && a.last_used.is_some()));
        assert_eq!(summary.artifacts, 2);
        assert_eq!(summary.bytes, found.iter().map(|a| a.size).sum::<u64>());
        assert_eq!(summary.errors, 0);
    }

    #[test]
    fn ignore_list_by_name_and_path() {
        let tmp = tempfile::tempdir().unwrap();
        let root = tmp.path().canonicalize().unwrap();
        project(&root.join("keep"));
        project(&root.join("x/skipme/p"));
        project(&root.join("y/p"));
        let ignore = vec![
            "skipme".to_string(),
            root.join("y").to_string_lossy().into_owned(),
        ];
        let (found, _) = run(std::slice::from_ref(&root), ignore);
        assert_eq!(found.len(), 1);
        assert_eq!(found[0].path, root.join("keep/node_modules"));
    }

    /// Node plus a cache location, like uv's cache holding unpacked venvs.
    struct WithCache(PathBuf);
    impl Provider for WithCache {
        fn id(&self) -> &'static str {
            "cache"
        }
        fn display_name(&self) -> &'static str {
            "Cache"
        }
        fn global_locations(&self) -> Vec<PathBuf> {
            vec![self.0.clone()]
        }
    }

    #[test]
    fn global_locations_are_not_scanned() {
        let tmp = tempfile::tempdir().unwrap();
        let root = tmp.path().canonicalize().unwrap();
        project(&root.join("app"));
        project(&root.join(".cache/uv/archive-v0/abc"));
        let providers: Vec<Box<dyn Provider>> =
            vec![Box::new(Node), Box::new(WithCache(root.join(".cache/uv")))];
        let (tx, rx) = mpsc::channel();
        scan(
            std::slice::from_ref(&root),
            &providers,
            &ScanOpts::default(),
            &tx,
        );
        drop(tx);
        let found: Vec<_> = rx
            .iter()
            .filter_map(|e| match e {
                ScanEvent::Found(a) => Some(a.path),
                _ => None,
            })
            .collect();
        assert_eq!(found, [root.join("app/node_modules")]);
    }

    #[test]
    fn missing_root_counts_as_error() {
        let tmp = tempfile::tempdir().unwrap();
        let (found, summary) = run(&[tmp.path().join("nope")], vec![]);
        assert!(found.is_empty());
        assert_eq!(summary.errors, 1);
    }

    #[cfg(unix)]
    #[test]
    fn does_not_follow_symlinks() {
        use std::os::unix::fs::symlink;
        let tmp = tempfile::tempdir().unwrap();
        let root = tmp.path().canonicalize().unwrap();
        project(&root.join("outside/p"));
        let scan_root = root.join("scan");
        project(&scan_root.join("real"));
        symlink(root.join("outside"), scan_root.join("link")).unwrap();
        symlink(&scan_root, scan_root.join("real/loop")).unwrap();
        let (found, summary) = run(std::slice::from_ref(&scan_root), vec![]);
        assert_eq!(found.len(), 1, "{found:?}");
        assert_eq!(found[0].path, scan_root.join("real/node_modules"));
        assert!(summary.dirs_seen < 20);
    }

    #[test]
    fn duplicate_roots_report_once() {
        let tmp = tempfile::tempdir().unwrap();
        let root = tmp.path().canonicalize().unwrap();
        project(&root.join("a"));
        let (found, _) = run(&[root.clone(), root.join("a")], vec![]);
        assert_eq!(found.len(), 1);
    }
}
