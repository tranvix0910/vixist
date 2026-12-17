use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use crate::{Artifact, ArtifactKind, Result};

/// A directory entry handed to [`Provider::detect_project`]. Cheap: no extra syscalls.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DirEntryInfo {
    /// File name (lossy UTF-8), e.g. `package.json`.
    pub name: String,
    /// True for real directories. Symlinks are never reported as directories.
    pub is_dir: bool,
}

/// An artifact found inside a project directory.
///
/// The walker sizes `path` as a whole, builds an [`Artifact`] with
/// `scope = Scope::Project(dir)`, and does not descend into `path`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ProjectHit {
    /// Absolute path of the artifact directory (must be inside `dir`).
    pub path: PathBuf,
    /// Display name, usually the artifact dir name (`node_modules`, `target`).
    pub name: String,
    pub kind: ArtifactKind,
    pub version: Option<String>,
}

/// An ecosystem's own clean command, e.g. `npm cache clean --force`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CleanCommand {
    pub program: String,
    pub args: Vec<String>,
}

/// One ecosystem (npm, cargo, brew, ...). Add an ecosystem by adding a provider.
pub trait Provider: Send + Sync {
    /// Stable short id stored in [`Artifact::provider`], e.g. `"npm"`.
    fn id(&self) -> &'static str;

    /// Name shown in the UI, e.g. `"npm"`, `"Homebrew"`.
    fn display_name(&self) -> &'static str;

    /// Global and cache directories this provider owns (env overrides resolved first).
    fn global_locations(&self) -> Vec<PathBuf> {
        Vec::new()
    }

    /// Called by the walker for every directory `dir` with its direct `entries`.
    /// Return the artifact dirs found there, or `None` when `dir` is not a project
    /// of this ecosystem. Must not do heavy I/O: no sizing, no recursion.
    fn detect_project(&self, _dir: &Path, _entries: &[DirEntryInfo]) -> Option<Vec<ProjectHit>> {
        None
    }

    /// Global packages, caches and toolchains, with `size` filled in
    /// (use [`crate::size::dir_size`]). Missing locations are not an error: return empty.
    fn list_global(&self) -> Result<Vec<Artifact>> {
        Ok(Vec::new())
    }

    /// Native command that cleans `artifact` better than deleting it, if any.
    fn native_clean_command(&self, _artifact: &Artifact) -> Option<CleanCommand> {
        None
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    struct Dummy;
    impl Provider for Dummy {
        fn id(&self) -> &'static str {
            "dummy"
        }
        fn display_name(&self) -> &'static str {
            "Dummy"
        }
    }

    #[test]
    fn defaults_are_empty_and_object_safe() {
        let p: Box<dyn Provider> = Box::new(Dummy);
        assert!(p.global_locations().is_empty());
        assert!(p.detect_project(Path::new("."), &[]).is_none());
        assert!(p.list_global().unwrap().is_empty());
    }
}
