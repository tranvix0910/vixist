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
    if meta.is_dir() {
        acc.bytes.fetch_add(dir_bytes(&meta), Ordering::Relaxed);
        walk(path, &acc);
    } else {
        acc.file(file_id(&meta), file_bytes(path, &meta));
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
    /// (volume, file id) of files already counted, so hardlinks count once.
    seen: Mutex<HashSet<(u64, u64)>>,
}

impl Acc {
    /// Count a file of `bytes`, unless a file with the same `id` was counted already.
    fn file(&self, id: Option<(u64, u64)>, bytes: u64) {
        if let Some(id) = id {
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
        self.bytes.fetch_add(bytes, Ordering::Relaxed);
    }
}

/// Rayon recursion: nested `par_iter` is work-stealing, so it is safe to call
/// from inside other rayon jobs (unlike a walker with its own busy check).
#[cfg(unix)]
fn walk(dir: &Path, acc: &Acc) {
    let Ok(rd) = fs::read_dir(dir) else { return };
    let entries: Vec<_> = rd.filter_map(|e| e.ok()).collect();
    entries.par_iter().for_each(|e| {
        let path = e.path();
        // symlink_metadata never follows. DirEntry::metadata is the same lstat on unix.
        let Ok(meta) = fs::symlink_metadata(&path) else {
            return;
        };
        if meta.is_dir() {
            acc.bytes.fetch_add(dir_bytes(&meta), Ordering::Relaxed);
            walk(&path, acc);
        } else {
            acc.file(file_id(&meta), file_bytes(&path, &meta));
        }
    });
}

/// Directories count too, like `du`.
#[cfg(unix)]
fn dir_bytes(meta: &Metadata) -> u64 {
    use std::os::unix::fs::MetadataExt;
    meta.blocks() * 512
}

#[cfg(unix)]
fn file_bytes(_path: &Path, meta: &Metadata) -> u64 {
    dir_bytes(meta)
}

#[cfg(unix)]
fn file_id(meta: &Metadata) -> Option<(u64, u64)> {
    use std::os::unix::fs::MetadataExt;
    (meta.nlink() > 1).then(|| (meta.dev(), meta.ino()))
}

/// Explorer's "size on disk" ignores directory entries and links themselves.
#[cfg(windows)]
fn dir_bytes(_meta: &Metadata) -> u64 {
    0
}

/// Only used for a single-file root, so one extra syscall is fine.
#[cfg(windows)]
fn file_bytes(path: &Path, meta: &Metadata) -> u64 {
    if meta.file_type().is_symlink() {
        return 0;
    }
    filesize::file_real_size_fast(path, meta).unwrap_or(meta.len())
}

/// A single file has nothing to be deduplicated against.
#[cfg(windows)]
fn file_id(_meta: &Metadata) -> Option<(u64, u64)> {
    None
}

/// One directory listing per directory: FileIdBothDirectoryInfo returns the id, allocation
/// size and attributes of every entry, so no file is opened. Every file id is deduplicated,
/// because the listing has no link count.
#[cfg(windows)]
fn walk(dir: &Path, acc: &Acc) {
    let Ok((volume, entries)) = win::list(dir) else {
        return walk_std(dir, acc);
    };
    let mut subdirs = Vec::new();
    for e in entries {
        // Reparse points (symlinks, junctions, mount points) are never followed.
        if e.dir && !e.reparse {
            subdirs.push(dir.join(&e.name));
        } else {
            let id = (e.id != 0).then_some((volume, e.id));
            acc.file(id, if e.dir { 0 } else { e.allocated });
        }
    }
    subdirs.par_iter().for_each(|d| walk(d, acc));
}

/// Fallback when a directory cannot be listed by handle (e.g. a file system without file ids).
/// DirEntry::metadata is free on Windows (FindNextFile returns it) and does not follow links.
// shortcut: no hardlink dedup and 4 KiB clusters assumed here; read the real cluster size if such volumes matter.
#[cfg(windows)]
fn walk_std(dir: &Path, acc: &Acc) {
    let Ok(rd) = fs::read_dir(dir) else { return };
    let entries: Vec<_> = rd.filter_map(|e| e.ok()).collect();
    entries.par_iter().for_each(|e| {
        let Ok(meta) = e.metadata() else { return };
        if meta.is_dir() {
            walk_std(&e.path(), acc);
        } else if meta.file_type().is_symlink() {
            acc.file(None, 0);
        } else {
            acc.file(None, meta.len().div_ceil(4096) * 4096);
        }
    });
}

#[cfg(windows)]
#[allow(unsafe_code)]
mod win {
    use std::ffi::OsString;
    use std::fs::OpenOptions;
    use std::io;
    use std::mem::{offset_of, MaybeUninit};
    use std::os::windows::ffi::OsStringExt;
    use std::os::windows::fs::OpenOptionsExt;
    use std::os::windows::io::AsRawHandle;
    use std::path::Path;

    use windows_sys::Win32::Foundation::ERROR_NO_MORE_FILES;
    use windows_sys::Win32::Storage::FileSystem::{
        FileIdBothDirectoryInfo, GetFileInformationByHandle, GetFileInformationByHandleEx,
        BY_HANDLE_FILE_INFORMATION, FILE_ATTRIBUTE_DIRECTORY, FILE_ATTRIBUTE_REPARSE_POINT,
        FILE_FLAG_BACKUP_SEMANTICS, FILE_FLAG_OPEN_REPARSE_POINT, FILE_ID_BOTH_DIR_INFO,
        FILE_LIST_DIRECTORY,
    };

    pub struct Entry {
        pub name: OsString,
        pub dir: bool,
        pub reparse: bool,
        pub allocated: u64,
        pub id: u64,
    }

    /// The volume serial of `dir` and every entry in it except `.` and `..`.
    pub fn list(dir: &Path) -> io::Result<(u64, Vec<Entry>)> {
        // std adds the \\?\ prefix for long paths. The handle closes when `f` drops.
        let f = OpenOptions::new()
            .access_mode(FILE_LIST_DIRECTORY)
            .custom_flags(FILE_FLAG_BACKUP_SEMANTICS | FILE_FLAG_OPEN_REPARSE_POINT)
            .open(dir)?;
        let h = f.as_raw_handle();
        let mut info = MaybeUninit::<BY_HANDLE_FILE_INFORMATION>::uninit();
        // SAFETY: `h` is an open handle owned by `f` for the whole call, and `info` points to
        // writable memory of exactly the type the function fills.
        if unsafe { GetFileInformationByHandle(h, info.as_mut_ptr()) } == 0 {
            return Err(io::Error::last_os_error());
        }
        // SAFETY: the call succeeded, so it initialized `info`.
        let volume = u64::from(unsafe { info.assume_init() }.dwVolumeSerialNumber);
        // 64 KiB as u64 words: FILE_ID_BOTH_DIR_INFO records need 8-byte alignment.
        let mut buf = vec![0u64; 8192];
        let len = buf.len() * 8;
        let mut out = Vec::new();
        loop {
            // SAFETY: `h` is open (see above) and `buf` is writable for `len` bytes.
            let ok = unsafe {
                GetFileInformationByHandleEx(
                    h,
                    FileIdBothDirectoryInfo,
                    buf.as_mut_ptr().cast(),
                    len as u32,
                )
            };
            if ok == 0 {
                let e = io::Error::last_os_error();
                return match e.raw_os_error() {
                    Some(c) if c == ERROR_NO_MORE_FILES as i32 => Ok((volume, out)),
                    _ => Err(e),
                };
            }
            // SAFETY: `buf` is an initialized allocation of `len` bytes; u8 has no alignment
            // or validity requirements, and the view ends before `buf` is written again.
            let bytes = unsafe { std::slice::from_raw_parts(buf.as_ptr().cast::<u8>(), len) };
            parse(bytes, &mut out);
        }
    }

    /// Read the records the OS wrote into `b`, linked by NextEntryOffset.
    fn parse(b: &[u8], out: &mut Vec<Entry>) {
        type I = FILE_ID_BOTH_DIR_INFO;
        let u32_at = |o: usize| u32::from_ne_bytes(b[o..o + 4].try_into().unwrap());
        let u64_at = |o: usize| u64::from_ne_bytes(b[o..o + 8].try_into().unwrap());
        let mut at = 0;
        loop {
            let attrs = u32_at(at + offset_of!(I, FileAttributes));
            let name_len = u32_at(at + offset_of!(I, FileNameLength)) as usize;
            let name_at = at + offset_of!(I, FileName);
            let name: Vec<u16> = b[name_at..name_at + name_len]
                .as_chunks::<2>()
                .0
                .iter()
                .map(|c| u16::from_ne_bytes(*c))
                .collect();
            if !matches!(name.as_slice(), [46] | [46, 46]) {
                out.push(Entry {
                    name: OsString::from_wide(&name),
                    dir: attrs & FILE_ATTRIBUTE_DIRECTORY != 0,
                    reparse: attrs & FILE_ATTRIBUTE_REPARSE_POINT != 0,
                    allocated: u64_at(at + offset_of!(I, AllocationSize)),
                    id: u64_at(at + offset_of!(I, FileId)),
                });
            }
            match u32_at(at + offset_of!(I, NextEntryOffset)) {
                0 => break,
                next => at += next as usize,
            }
        }
    }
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

    /// `cargo test -p vixist-core --release -- --ignored --nocapture bench_dir_size_50k_files`
    #[test]
    #[ignore]
    fn bench_dir_size_50k_files() {
        let tmp = tempfile::tempdir().unwrap();
        // node_modules-like: 500 packages with 100 small files each.
        for p in 0..500 {
            let d = tmp.path().join(format!("pkg{p}/lib"));
            fs::create_dir_all(&d).unwrap();
            for f in 0..100 {
                fs::write(d.join(format!("f{f}.js")), b"module.exports = 1;\n").unwrap();
            }
        }
        let start = std::time::Instant::now();
        let s = dir_size(tmp.path());
        let took = start.elapsed();
        assert_eq!(s.files, 50_000);
        println!("dir_size: 50000 files in {took:?} ({} bytes)", s.bytes);
    }

    #[test]
    fn long_paths_and_many_entries() {
        let tmp = tempfile::tempdir().unwrap();
        // Deeper than MAX_PATH (260) on Windows, and more entries than one 64 KiB listing call.
        let deep = (0..12).fold(tmp.path().to_path_buf(), |p, i| {
            p.join(format!("{i:02}-{}", "d".repeat(30)))
        });
        write(&deep.join("f"), 5000);
        for i in 0..1500 {
            write(
                &tmp.path()
                    .join(format!("wide/file-with-a-longer-name-{i:04}")),
                1,
            );
        }
        let s = dir_size(tmp.path());
        assert_eq!(s.files, 1501);
        assert!(s.bytes >= 5000 + 1500, "{s:?}");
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
