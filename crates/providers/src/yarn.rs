//! Yarn: node_modules, .yarn/cache and the global cache.

use std::path::{Path, PathBuf};

use vixist_core::{Artifact, CleanCommand, DirEntryInfo, ProjectHit, Provider, Result};

use crate::util;

pub struct Yarn;

const V1_CACHE: &str = "yarn cache";

impl Provider for Yarn {
    fn id(&self) -> &'static str {
        "yarn"
    }

    fn display_name(&self) -> &'static str {
        "Yarn"
    }

    fn global_locations(&self) -> Vec<PathBuf> {
        v1_cache().into_iter().chain(berry_cache()).collect()
    }

    fn detect_project(&self, dir: &Path, entries: &[DirEntryInfo]) -> Option<Vec<ProjectHit>> {
        util::node_project_hits(self.id(), dir, entries)
    }

    fn list_global(&self) -> Result<Vec<Artifact>> {
        let v1 = v1_cache().and_then(|p| util::cache_artifact(self.id(), V1_CACHE, p));
        let berry =
            berry_cache().and_then(|p| util::cache_artifact(self.id(), "yarn berry cache", p));
        Ok(v1.into_iter().chain(berry).collect())
    }

    fn native_clean_command(&self, artifact: &Artifact) -> Option<CleanCommand> {
        // Berry's `yarn cache clean` acts on the current project, so only v1 gets one.
        (artifact.name == V1_CACHE).then(|| util::node_cmd("yarn", &["cache", "clean"]))
    }
}

/// Yarn v1 global cache.
fn v1_cache() -> Option<PathBuf> {
    util::env_path(&["YARN_CACHE_FOLDER"], || {
        let rel = if cfg!(target_os = "macos") {
            "Yarn"
        } else if cfg!(windows) {
            "Yarn/Cache"
        } else {
            "yarn"
        };
        dirs::cache_dir().map(|c| c.join(rel))
    })
}

/// Yarn berry (v2+) global cache.
fn berry_cache() -> Option<PathBuf> {
    util::env_path(&["YARN_GLOBAL_FOLDER"], default_berry_folder).map(|g| g.join("cache"))
}

/// Berry's default globalFolder: `%LOCALAPPDATA%\Yarn\Berry` on Windows,
/// `$XDG_DATA_HOME/yarn/berry` when set, else `~/.yarn/berry`.
fn default_berry_folder() -> Option<PathBuf> {
    if cfg!(windows) {
        return dirs::data_local_dir().map(|d| d.join("Yarn").join("Berry"));
    }
    util::env_path(&["XDG_DATA_HOME"], || None)
        .map(|d| d.join("yarn").join("berry"))
        .or_else(|| util::home_join(".yarn/berry"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn caches_from_env() {
        let dir = tempfile::tempdir().unwrap();
        let v1 = dir.path().join("v1");
        let global = dir.path().join("berry");
        std::fs::create_dir_all(&v1).unwrap();
        std::fs::create_dir_all(global.join("cache")).unwrap();
        // Only this test reads these variables.
        std::env::set_var("YARN_CACHE_FOLDER", &v1);
        std::env::set_var("YARN_GLOBAL_FOLDER", &global);

        let all = Yarn.list_global().unwrap();
        let paths: Vec<_> = all.iter().map(|a| a.path.clone()).collect();
        assert_eq!(paths, [v1, global.join("cache")]);
        assert_eq!(
            Yarn.native_clean_command(&all[0]).unwrap().args,
            ["cache", "clean"]
        );
        assert!(Yarn.native_clean_command(&all[1]).is_none());
    }
}
