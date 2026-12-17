//! Terraform: .terraform dirs and the plugin cache.

use std::path::Path;

use vixist_core::{ArtifactKind, DirEntryInfo, ProjectHit, Provider};

use crate::util::has_dir;

pub struct Terraform;

impl Provider for Terraform {
    fn id(&self) -> &'static str {
        "terraform"
    }

    fn display_name(&self) -> &'static str {
        "Terraform"
    }

    /// Reports `.terraform/providers` and `.terraform/modules` separately, not the whole
    /// `.terraform`: both are re-downloaded by `terraform init`, while the backend state
    /// file next to them is kept.
    fn detect_project(&self, dir: &Path, entries: &[DirEntryInfo]) -> Option<Vec<ProjectHit>> {
        let has_tf = entries
            .iter()
            .any(|e| !e.is_dir && (e.name.ends_with(".tf") || e.name.ends_with(".tf.json")));
        if !has_tf || !has_dir(entries, ".terraform") {
            return None;
        }
        let hits: Vec<_> = ["providers", "modules"]
            .into_iter()
            .map(|sub| dir.join(".terraform").join(sub))
            .filter(|p| p.symlink_metadata().is_ok_and(|m| m.is_dir()))
            .map(|path| ProjectHit {
                name: format!(".terraform/{}", path.file_name().unwrap().to_string_lossy()),
                path,
                kind: ArtifactKind::Dependencies,
                version: None,
            })
            .collect();
        (!hits.is_empty()).then_some(hits)
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use std::fs;

    pub(crate) fn entries(dir: &Path) -> Vec<DirEntryInfo> {
        fs::read_dir(dir)
            .unwrap()
            .map(|e| {
                let e = e.unwrap();
                DirEntryInfo {
                    name: e.file_name().to_string_lossy().into(),
                    is_dir: e.file_type().unwrap().is_dir(),
                }
            })
            .collect()
    }

    #[test]
    fn detects_providers_and_modules() {
        let tmp = tempfile::tempdir().unwrap();
        let d = tmp.path();
        fs::write(d.join("main.tf"), "").unwrap();
        fs::create_dir_all(d.join(".terraform/providers/registry.terraform.io")).unwrap();
        fs::create_dir_all(d.join(".terraform/modules/vpc")).unwrap();
        fs::write(d.join(".terraform/terraform.tfstate"), "{}").unwrap();

        let hits = Terraform.detect_project(d, &entries(d)).unwrap();
        let names: Vec<_> = hits.iter().map(|h| h.name.as_str()).collect();
        assert_eq!(names, [".terraform/providers", ".terraform/modules"]);
        assert_eq!(hits[0].path, d.join(".terraform/providers"));
    }

    #[test]
    fn ignores_dirs_without_tf_files_or_terraform_dir() {
        let tmp = tempfile::tempdir().unwrap();
        let d = tmp.path();
        fs::create_dir_all(d.join(".terraform/providers")).unwrap();
        assert!(Terraform.detect_project(d, &entries(d)).is_none());

        fs::write(d.join("main.tf"), "").unwrap();
        fs::remove_dir_all(d.join(".terraform")).unwrap();
        assert!(Terraform.detect_project(d, &entries(d)).is_none());
    }
}
