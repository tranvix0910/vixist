//! pnpm: node_modules and the content-addressable store.

use std::path::{Path, PathBuf};

use vixist_core::{Artifact, CleanCommand, DirEntryInfo, ProjectHit, Provider, Result, Scope};

use crate::util;

pub struct Pnpm;

impl Provider for Pnpm {
    fn id(&self) -> &'static str {
        "pnpm"
    }

    fn display_name(&self) -> &'static str {
        "pnpm"
    }

    fn global_locations(&self) -> Vec<PathBuf> {
        store_dir().into_iter().collect()
    }

    fn detect_project(&self, dir: &Path, entries: &[DirEntryInfo]) -> Option<Vec<ProjectHit>> {
        util::node_project_hits(self.id(), dir, entries)
    }

    fn list_global(&self) -> Result<Vec<Artifact>> {
        Ok(store_dir()
            .and_then(|p| util::cache_artifact(self.id(), "pnpm store", p))
            .into_iter()
            .collect())
    }

    fn native_clean_command(&self, artifact: &Artifact) -> Option<CleanCommand> {
        (artifact.scope == Scope::Cache).then(|| util::node_cmd("pnpm", &["store", "prune"]))
    }
}

/// The store root (it holds versioned dirs such as `v10`).
fn store_dir() -> Option<PathBuf> {
    util::env_path(&["PNPM_STORE_DIR", "npm_config_store_dir"], || {
        util::env_path(&["PNPM_HOME"], default_home).map(|h| h.join("store"))
    })
}

#[cfg(target_os = "macos")]
fn default_home() -> Option<PathBuf> {
    util::home_join("Library/pnpm")
}

#[cfg(windows)]
fn default_home() -> Option<PathBuf> {
    util::env_path(&["LOCALAPPDATA"], dirs::data_local_dir).map(|d| d.join("pnpm"))
}

#[cfg(not(any(target_os = "macos", windows)))]
fn default_home() -> Option<PathBuf> {
    util::env_path(&["XDG_DATA_HOME"], || util::home_join(".local/share")).map(|d| d.join("pnpm"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn store_from_env() {
        let dir = tempfile::tempdir().unwrap();
        std::fs::create_dir_all(dir.path().join("v10/files")).unwrap();
        // Only this test reads this variable.
        std::env::set_var("PNPM_STORE_DIR", dir.path());
        let all = Pnpm.list_global().unwrap();
        assert_eq!(all.len(), 1);
        assert_eq!(all[0].path, dir.path());
        assert_eq!(all[0].scope, Scope::Cache);
        assert_eq!(
            Pnpm.native_clean_command(&all[0]).unwrap().args,
            ["store", "prune"]
        );
    }
}
