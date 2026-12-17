//! Python: .venv / __pycache__, pip cache and uv cache.

use std::path::{Path, PathBuf};

use vixist_core::size::dir_size;
use vixist_core::{
    Artifact, ArtifactKind, CleanCommand, DirEntryInfo, ProjectHit, Provider, Result, Scope,
};

use crate::util::env_path;

pub struct Python;

impl Provider for Python {
    fn id(&self) -> &'static str {
        "python"
    }

    fn display_name(&self) -> &'static str {
        "Python"
    }

    fn global_locations(&self) -> Vec<PathBuf> {
        [pip_cache_dir(), uv_cache_dir()]
            .into_iter()
            .flatten()
            .collect()
    }

    fn list_global(&self) -> Result<Vec<Artifact>> {
        Ok(list_caches(pip_cache_dir(), uv_cache_dir()))
    }

    fn native_clean_command(&self, a: &Artifact) -> Option<CleanCommand> {
        let (program, args): (&str, &[&str]) = match a.name.as_str() {
            "pip cache" => ("pip", &["cache", "purge"]),
            "uv cache" => ("uv", &["cache", "clean"]),
            _ => return None,
        };
        Some(CleanCommand {
            program: program.into(),
            args: args.iter().map(|s| s.to_string()).collect(),
        })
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

/// `PIP_CACHE_DIR`, else ~/Library/Caches/pip, %LOCALAPPDATA%\pip\Cache or ~/.cache/pip.
fn pip_cache_dir() -> Option<PathBuf> {
    env_path(&["PIP_CACHE_DIR"], || {
        #[cfg(windows)]
        return dirs::cache_dir().map(|d| d.join("pip").join("Cache"));
        #[cfg(not(windows))]
        return dirs::cache_dir().map(|d| d.join("pip"));
    })
}

/// `UV_CACHE_DIR`, else `$XDG_CACHE_HOME/uv`, else %LOCALAPPDATA%\uv\cache or ~/.cache/uv.
/// uv uses ~/.cache on macOS too, not ~/Library/Caches.
fn uv_cache_dir() -> Option<PathBuf> {
    env_path(&["UV_CACHE_DIR"], || {
        #[cfg(windows)]
        return dirs::cache_dir().map(|d| d.join("uv").join("cache"));
        #[cfg(not(windows))]
        return env_path(&["XDG_CACHE_HOME"], || crate::util::home_join(".cache"))
            .map(|d| d.join("uv"));
    })
}

/// One cache artifact per existing cache dir.
fn list_caches(pip: Option<PathBuf>, uv: Option<PathBuf>) -> Vec<Artifact> {
    [("pip cache", pip), ("uv cache", uv)]
        .into_iter()
        .filter_map(|(name, p)| Some((name, p?)))
        .filter(|(_, p)| p.symlink_metadata().is_ok_and(|m| m.is_dir()))
        .map(|(name, path)| Artifact {
            provider: "python".into(),
            name: name.into(),
            version: None,
            size: dir_size(&path).bytes,
            path,
            scope: Scope::Cache,
            kind: ArtifactKind::Cache,
            last_used: None,
            stale: false,
            safety: Default::default(),
            safety_reason: String::new(),
        })
        .collect()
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

    #[test]
    fn lists_existing_caches_with_native_clean() {
        let tmp = tempfile::tempdir().unwrap();
        let pip = tmp.path().join("pip");
        fs::create_dir_all(pip.join("http-v2")).unwrap();
        let uv_missing = tmp.path().join("uv");

        let list = list_caches(Some(pip.clone()), Some(uv_missing));
        assert_eq!(list.len(), 1);
        assert_eq!((list[0].name.as_str(), &list[0].path), ("pip cache", &pip));
        assert_eq!(list[0].scope, Scope::Cache);
        let cmd = Python.native_clean_command(&list[0]).unwrap();
        assert_eq!(
            (cmd.program.as_str(), cmd.args),
            ("pip", vec!["cache".into(), "purge".into()])
        );

        let uv = tmp.path().join("uv");
        fs::create_dir_all(&uv).unwrap();
        let list = list_caches(None, Some(uv));
        let cmd = Python.native_clean_command(&list[0]).unwrap();
        assert_eq!(cmd.program, "uv");
        assert_eq!(cmd.args, ["cache", "clean"]);
    }

    #[test]
    fn cache_env_overrides_win() {
        // Only this test touches PIP_CACHE_DIR and UV_CACHE_DIR.
        std::env::set_var("PIP_CACHE_DIR", "/tmp/vixist-pip");
        std::env::set_var("UV_CACHE_DIR", "/tmp/vixist-uv");
        assert_eq!(
            Python.global_locations(),
            [
                PathBuf::from("/tmp/vixist-pip"),
                PathBuf::from("/tmp/vixist-uv")
            ]
        );
        std::env::remove_var("PIP_CACHE_DIR");
        std::env::remove_var("UV_CACHE_DIR");
    }
}
