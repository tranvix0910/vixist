//! Python: .venv / __pycache__, pip cache and uv cache.

use std::path::Path;

use vixist_core::{ArtifactKind, DirEntryInfo, ProjectHit, Provider};

pub struct Python;

impl Provider for Python {
    fn id(&self) -> &'static str {
        "python"
    }

    fn display_name(&self) -> &'static str {
        "Python"
    }

    /// Any child dir holding `pyvenv.cfg` is a virtualenv (`.venv`, `venv`, or any name).
    /// Each `__pycache__` is its own hit: a hit is a single dir, and the UI groups hits
    /// by project, so aggregating here would need a walk this hook must not do.
    fn detect_project(&self, dir: &Path, entries: &[DirEntryInfo]) -> Option<Vec<ProjectHit>> {
        let hits: Vec<_> = entries
            .iter()
            .filter(|e| e.is_dir)
            .filter_map(|e| {
                let path = dir.join(&e.name);
                if e.name == "__pycache__" {
                    return Some(ProjectHit {
                        path,
                        name: e.name.clone(),
                        kind: ArtifactKind::BuildOutput,
                        version: None,
                    });
                }
                let cfg = std::fs::read_to_string(path.join("pyvenv.cfg")).ok()?;
                Some(ProjectHit {
                    path,
                    name: e.name.clone(),
                    kind: ArtifactKind::Dependencies,
                    version: venv_version(&cfg),
                })
            })
            .collect();
        (!hits.is_empty()).then_some(hits)
    }
}

/// Python version from pyvenv.cfg (`version = 3.12.1`, or uv's `version_info = 3.12.1`).
fn venv_version(cfg: &str) -> Option<String> {
    cfg.lines().find_map(|l| {
        let (k, v) = l.split_once('=')?;
        matches!(k.trim(), "version" | "version_info").then(|| v.trim().to_string())
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::terraform::tests::entries;
    use std::fs;

    #[test]
    fn detects_venvs_by_pyvenv_cfg_and_pycache() {
        let tmp = tempfile::tempdir().unwrap();
        let d = tmp.path();
        fs::create_dir_all(d.join(".venv")).unwrap();
        fs::write(
            d.join(".venv/pyvenv.cfg"),
            "home = /usr/bin\nversion = 3.12.1\n",
        )
        .unwrap();
        fs::create_dir_all(d.join("myenv")).unwrap();
        fs::write(d.join("myenv/pyvenv.cfg"), "version_info = 3.11.9\n").unwrap();
        fs::create_dir_all(d.join("venv")).unwrap(); // no pyvenv.cfg: not a venv
        fs::create_dir_all(d.join("__pycache__")).unwrap();
        fs::write(d.join("pyvenv.cfg"), "").unwrap(); // a file, not a dir

        let mut hits = Python.detect_project(d, &entries(d)).unwrap();
        hits.sort_by(|a, b| a.name.cmp(&b.name));
        let got: Vec<_> = hits
            .iter()
            .map(|h| (h.name.as_str(), h.kind, h.version.as_deref()))
            .collect();
        assert_eq!(
            got,
            [
                (".venv", ArtifactKind::Dependencies, Some("3.12.1")),
                ("__pycache__", ArtifactKind::BuildOutput, None),
                ("myenv", ArtifactKind::Dependencies, Some("3.11.9")),
            ]
        );
    }

    #[test]
    fn plain_dir_is_not_a_project() {
        let tmp = tempfile::tempdir().unwrap();
        fs::create_dir_all(tmp.path().join("src")).unwrap();
        assert!(Python
            .detect_project(tmp.path(), &entries(tmp.path()))
            .is_none());
    }
}
