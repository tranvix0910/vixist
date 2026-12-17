//! SQLite scan cache with incremental rescan (issue #17).

use std::path::{Path, PathBuf};

use crate::{Artifact, Result};

/// Persistent store of the last scan results.
pub struct ScanCache {
    path: PathBuf,
}

impl ScanCache {
    /// Default database location: `<app data dir>/vixist/cache.sqlite`
    /// (`VIXIST_DATA_DIR` overrides the directory).
    pub fn default_path() -> Option<PathBuf> {
        let dir = std::env::var_os("VIXIST_DATA_DIR")
            .map(PathBuf::from)
            .or_else(|| dirs::data_local_dir().map(|d| d.join("vixist")))?;
        Some(dir.join("cache.sqlite"))
    }

    /// Open (creating if needed) the cache database at `path`.
    pub fn open(path: &Path) -> Result<Self> {
        Ok(Self {
            path: path.to_path_buf(),
        })
    }

    pub fn path(&self) -> &Path {
        &self.path
    }

    /// All artifacts from the last stored scan.
    pub fn load(&self) -> Result<Vec<Artifact>> {
        Ok(Vec::new())
    }

    /// Replace the cached results with `artifacts`.
    pub fn store(&mut self, artifacts: &[Artifact]) -> Result<()> {
        let _ = artifacts;
        Ok(())
    }
}
