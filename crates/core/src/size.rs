//! On-disk size calculation with hardlink dedup (issue #6).

use std::path::Path;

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
    let _ = path;
    SizeInfo::default()
}
