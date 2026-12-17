//! Rust: target/ dirs, cargo home (registry, git) and rustup toolchains.

use std::path::Path;

use vixist_core::{ArtifactKind, DirEntryInfo, ProjectHit, Provider};

use crate::util::{has_dir, has_file};

pub struct Cargo;

impl Provider for Cargo {
    fn id(&self) -> &'static str {
        "cargo"
    }

    fn display_name(&self) -> &'static str {
        "Rust"
    }

    /// A `target/` is claimed only by the dir that contains it, so a workspace's shared
    /// target is reported once at the root and member crates report nothing.
    fn detect_project(&self, dir: &Path, entries: &[DirEntryInfo]) -> Option<Vec<ProjectHit>> {
        if !has_file(entries, "Cargo.toml") || !has_dir(entries, "target") {
            return None;
        }
        let path = dir.join("target");
        // Cargo writes these markers; without them `target/` may be a user folder.
        let is_cargo_target = ["CACHEDIR.TAG", ".rustc_info.json"]
            .iter()
            .any(|m| path.join(m).is_file());
        is_cargo_target.then(|| {
            vec![ProjectHit {
                path,
                name: "target".into(),
                kind: ArtifactKind::BuildOutput,
                version: None,
            }]
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::terraform::tests::entries;
    use std::fs;

    fn krate(dir: &Path) {
        fs::create_dir_all(dir).unwrap();
        fs::write(dir.join("Cargo.toml"), "").unwrap();
    }

    #[test]
    fn workspace_target_is_counted_once() {
        let tmp = tempfile::tempdir().unwrap();
        let root = tmp.path();
        krate(root);
        krate(&root.join("crates/a"));
        fs::create_dir_all(root.join("target/debug")).unwrap();
        fs::write(root.join("target/CACHEDIR.TAG"), "").unwrap();

        let hits = Cargo.detect_project(root, &entries(root)).unwrap();
        assert_eq!(hits.len(), 1);
        assert_eq!(hits[0].path, root.join("target"));
        assert_eq!(hits[0].kind, ArtifactKind::BuildOutput);

        let member = root.join("crates/a");
        assert!(Cargo.detect_project(&member, &entries(&member)).is_none());
    }

    #[test]
    fn ignores_target_without_cargo_markers() {
        let tmp = tempfile::tempdir().unwrap();
        let d = tmp.path();
        krate(d);
        fs::create_dir_all(d.join("target")).unwrap();
        assert!(Cargo.detect_project(d, &entries(d)).is_none());

        fs::write(d.join("target/.rustc_info.json"), "{}").unwrap();
        assert!(Cargo.detect_project(d, &entries(d)).is_some());
    }
}
