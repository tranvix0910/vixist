//! On-disk size calculation with hardlink dedup (issue #6).

use std::collections::HashSet;
use std::fs::{self, Metadata};
use std::path::Path;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::Mutex;

use rayon::prelude::*;
use serde::{Deserialize, Serialize};

/// Size of a file tree.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct SizeInfo {
    /// Allocated bytes on disk; each hardlinked file counted once.
    pub bytes: u64,
    pub files: u64,
}

/// Size `path` recursively (a file or a directory). Never follows symlinks or
/// junctions. Unreadable entries are skipped; a missing path returns zero.
pub fn dir_size(path: &Path) -> SizeInfo {
    let Ok(meta) = fs::symlink_metadata(path) else {
        return SizeInfo::default();
    };
    let acc = Acc::default();
    acc.add(path, &meta);
    if meta.is_dir() {
        walk(path, &acc);
    }
    SizeInfo {
        bytes: acc.bytes.into_inner(),
        files: acc.files.into_inner(),
    }
}

#[derive(Default)]
struct Acc {
    bytes: AtomicU64,
    files: AtomicU64,
    /// File ids of multiply-linked files already counted.
    seen: Mutex<HashSet<(u64, u64)>>,
}

impl Acc {
    fn add(&self, path: &Path, meta: &Metadata) {
        if !meta.is_dir() {
            if let Some(id) = file_id(path, meta) {
                if !self
                    .seen
                    .lock()
                    .unwrap_or_else(|e| e.into_inner())
                    .insert(id)
                {
                    return;
                }
            }
            self.files.fetch_add(1, Ordering::Relaxed);
        }
        self.bytes
            .fetch_add(allocated(path, meta), Ordering::Relaxed);
    }
}

/// Rayon recursion: nested `par_iter` is work-stealing, so it is safe to call
/// from inside other rayon jobs (unlike a walker with its own busy check).
fn walk(dir: &Path, acc: &Acc) {
    let Ok(rd) = fs::read_dir(dir) else { return };
    let entries: Vec<_> = rd.filter_map(|e| e.ok()).collect();
    entries.par_iter().for_each(|e| {
        let path = e.path();
        // symlink_metadata never follows; on Windows junctions report as symlinks.
        let Ok(meta) = fs::symlink_metadata(&path) else {
            return;
        };
        acc.add(&path, &meta);
        if meta.is_dir() {
            walk(&path, acc);
        }
    });
}

#[cfg(unix)]
fn allocated(_path: &Path, meta: &Metadata) -> u64 {
    // Directories count too, like `du`.
    use std::os::unix::fs::MetadataExt;
    meta.blocks() * 512
}

#[cfg(not(unix))]
fn allocated(path: &Path, meta: &Metadata) -> u64 {
    // Explorer's "size on disk" ignores directory entries and links themselves.
    if meta.is_dir() || meta.file_type().is_symlink() {
        return 0;
    }
    filesize::file_real_size_fast(path, meta).unwrap_or(meta.len())
}

#[cfg(unix)]
fn file_id(_path: &Path, meta: &Metadata) -> Option<(u64, u64)> {
    use std::os::unix::fs::MetadataExt;
    (meta.nlink() > 1).then(|| (meta.dev(), meta.ino()))
}

#[cfg(windows)]
fn file_id(path: &Path, meta: &Metadata) -> Option<(u64, u64)> {
    use winapi_util::{file, Handle};
    if meta.file_type().is_symlink() {
        return None;
    }
    // shortcut: opens every file (std's file_index is unstable), slower on huge trees.
    let info = file::information(Handle::from_path_any(path).ok()?).ok()?;
    (info.number_of_links() > 1).then(|| (info.volume_serial_number(), info.file_index()))
}

#[cfg(not(any(unix, windows)))]
fn file_id(_path: &Path, _meta: &Metadata) -> Option<(u64, u64)> {
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    fn write(path: &Path, len: usize) {
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(path, vec![b'x'; len]).unwrap();
    }

    #[test]
    fn missing_path_is_zero() {
        let tmp = tempfile::tempdir().unwrap();
        assert_eq!(dir_size(&tmp.path().join("nope")), SizeInfo::default());
    }

    #[test]
    fn single_file() {
        let tmp = tempfile::tempdir().unwrap();
        let f = tmp.path().join("a");
        write(&f, 10_000);
        let s = dir_size(&f);
        assert_eq!(s.files, 1);
        assert!(s.bytes >= 10_000, "{s:?}");
    }

    #[test]
    fn counts_nested_files() {
        let tmp = tempfile::tempdir().unwrap();
        write(&tmp.path().join("a"), 5000);
        write(&tmp.path().join("d/e/b"), 5000);
        let s = dir_size(tmp.path());
        assert_eq!(s.files, 2);
        assert!(s.bytes >= 10_000, "{s:?}");
    }

    #[test]
    fn hardlinks_counted_once() {
        let tmp = tempfile::tempdir().unwrap();
        // pnpm-style: a store plus projects hardlinking into it.
        let store = tmp.path().join("store/pkg");
        write(&store, 100_000);
        let single = dir_size(tmp.path()).bytes;
        for i in 0..3 {
            let p = tmp.path().join(format!("proj{i}/node_modules/pkg"));
            fs::create_dir_all(p.parent().unwrap()).unwrap();
            fs::hard_link(&store, &p).unwrap();
        }
        let s = dir_size(tmp.path());
        assert_eq!(s.files, 1);
        // Only the new directories' own blocks may add up.
        assert!(s.bytes < single + 50_000, "{s:?} vs {single}");
    }

    #[cfg(unix)]
    #[test]
    fn does_not_follow_symlinks() {
        let tmp = tempfile::tempdir().unwrap();
        write(&tmp.path().join("outside/big"), 1_000_000);
        let inside = tmp.path().join("inside");
        fs::create_dir(&inside).unwrap();
        std::os::unix::fs::symlink(tmp.path().join("outside"), inside.join("link")).unwrap();
        std::os::unix::fs::symlink(&inside, inside.join("loop")).unwrap();
        let s = dir_size(&inside);
        assert!(s.bytes < 100_000, "{s:?}");
    }

    #[cfg(target_os = "macos")]
    #[test]
    fn matches_du_sk() {
        let tmp = tempfile::tempdir().unwrap();
        let root = tmp.path();
        for i in 0..20 {
            write(&root.join(format!("d{}/f{i}", i % 4)), 1000 * i + 1);
        }
        write(&root.join("store/big"), 300_000);
        fs::hard_link(root.join("store/big"), root.join("d0/big-link")).unwrap();
        std::os::unix::fs::symlink(root.join("store"), root.join("d1/store-link")).unwrap();
        let out = std::process::Command::new("du")
            .arg("-sk")
            .arg(root)
            .output()
            .unwrap();
        let du_kb: u64 = String::from_utf8(out.stdout)
            .unwrap()
            .split_whitespace()
            .next()
            .unwrap()
            .parse()
            .unwrap();
        assert_eq!(dir_size(root).bytes / 1024, du_kb);
    }
}
