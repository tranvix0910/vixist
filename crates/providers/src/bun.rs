//! Bun: node_modules and ~/.bun/install/cache.

use std::path::{Path, PathBuf};

use vixist_core::{Artifact, CleanCommand, DirEntryInfo, ProjectHit, Provider, Result, Scope};

use crate::util;

pub struct Bun;

impl Provider for Bun {
    fn id(&self) -> &'static str {
        "bun"
    }

    fn display_name(&self) -> &'static str {
        "Bun"
    }

    fn global_locations(&self) -> Vec<PathBuf> {
        cache_dir().into_iter().collect()
    }

    fn detect_project(&self, dir: &Path, entries: &[DirEntryInfo]) -> Option<Vec<ProjectHit>> {
        util::node_project_hits(self.id(), dir, entries)
    }

    fn list_global(&self) -> Result<Vec<Artifact>> {
        Ok(cache_dir()
            .and_then(|p| util::cache_artifact(self.id(), "bun cache", p))
            .into_iter()
            .collect())
    }

    fn native_clean_command(&self, artifact: &Artifact) -> Option<CleanCommand> {
        (artifact.scope == Scope::Cache).then(|| util::node_cmd("bun", &["pm", "cache", "rm"]))
    }
}

fn cache_dir() -> Option<PathBuf> {
    util::env_path(&["BUN_INSTALL_CACHE_DIR"], || {
        util::env_path(&["BUN_INSTALL"], || util::home_join(".bun"))
            .map(|b| b.join("install").join("cache"))
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cache_from_env() {
        let dir = tempfile::tempdir().unwrap();
        // Only this test reads this variable.
        std::env::set_var("BUN_INSTALL_CACHE_DIR", dir.path());
        let all = Bun.list_global().unwrap();
        assert_eq!(all.len(), 1);
        assert_eq!(all[0].path, dir.path());
        assert_eq!(
            Bun.native_clean_command(&all[0]).unwrap().args,
            ["pm", "cache", "rm"]
        );

        std::env::set_var("BUN_INSTALL_CACHE_DIR", dir.path().join("missing"));
        assert!(Bun.list_global().unwrap().is_empty());
    }
}
