//! winget: installed packages and caches.
//!
//! Limits: winget has no on-disk package database we can read cheaply, and `winget list`
//! is slow and prints an unstructured table. So this provider only reports what lives in
//! winget's own dirs:
//! - portable packages in `%LOCALAPPDATA%\Microsoft\WinGet\Packages\<Id>_<Source>`
//!   (version unknown: winget does not write it there),
//! - the installer download cache `%TEMP%\WinGet`.
//!
//! MSI/EXE/MSIX installs land in Program Files or WindowsApps and are not listed here.

use std::path::{Path, PathBuf};

use vixist_core::size::dir_size;
use vixist_core::{Artifact, ArtifactKind, CleanCommand, Provider, Result, Scope};

use crate::util::subdirs;

pub struct Winget;

impl Provider for Winget {
    fn id(&self) -> &'static str {
        "winget"
    }

    fn display_name(&self) -> &'static str {
        "winget"
    }

    fn global_locations(&self) -> Vec<PathBuf> {
        [packages_dir(), Some(cache_dir())]
            .into_iter()
            .flatten()
            .collect()
    }

    fn list_global(&self) -> Result<Vec<Artifact>> {
        let mut out = packages_dir().map_or_else(Vec::new, |d| packages(&d));
        let c = cache_dir();
        if c.is_dir() {
            out.push(artifact(
                "download cache".into(),
                c,
                Scope::Cache,
                ArtifactKind::Cache,
            ));
        }
        Ok(out)
    }

    fn native_clean_command(&self, artifact: &Artifact) -> Option<CleanCommand> {
        (artifact.scope == Scope::Global).then(|| CleanCommand {
            program: "winget".into(),
            args: ["uninstall", "--id", &artifact.name, "--exact"]
                .map(String::from)
                .to_vec(),
        })
    }
}

/// `%LOCALAPPDATA%\Microsoft\WinGet\Packages`.
fn packages_dir() -> Option<PathBuf> {
    dirs::data_local_dir().map(|d| d.join("Microsoft").join("WinGet").join("Packages"))
}

/// `%TEMP%\WinGet`, where winget downloads installers.
fn cache_dir() -> PathBuf {
    std::env::temp_dir().join("WinGet")
}

/// One artifact per portable package dir, named by package id.
fn packages(dir: &Path) -> Vec<Artifact> {
    subdirs(dir)
        .into_iter()
        .map(|(name, path)| {
            artifact(
                package_id(&name).into(),
                path,
                Scope::Global,
                ArtifactKind::Package,
            )
        })
        .collect()
}

/// `BurntSushi.ripgrep.MSVC_Microsoft.Winget.Source_8wekyb3d8bbwe` -> `BurntSushi.ripgrep.MSVC`.
/// Ids may contain `_`, so cut at the known source suffix, else at the last `_`.
fn package_id(dir_name: &str) -> &str {
    dir_name
        .split_once("_Microsoft.Winget.Source_")
        .or_else(|| dir_name.rsplit_once('_'))
        .map_or(dir_name, |(id, _)| id)
}

fn artifact(name: String, path: PathBuf, scope: Scope, kind: ArtifactKind) -> Artifact {
    Artifact {
        provider: "winget".into(),
        name,
        version: None,
        size: dir_size(&path).bytes,
        path,
        scope,
        kind,
        last_used: None,
        stale: false,
        safety: Default::default(),
        safety_reason: String::new(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn lists_fixture_packages() {
        let tmp = tempfile::tempdir().unwrap();
        std::fs::create_dir_all(
            tmp.path()
                .join("BurntSushi.ripgrep.MSVC_Microsoft.Winget.Source_8wekyb3d8bbwe"),
        )
        .unwrap();
        let a = packages(tmp.path());
        assert_eq!(a.len(), 1);
        assert_eq!(a[0].name, "BurntSushi.ripgrep.MSVC");
        assert_eq!(
            Winget.native_clean_command(&a[0]).unwrap().args,
            ["uninstall", "--id", "BurntSushi.ripgrep.MSVC", "--exact"]
        );
        assert!(packages(&tmp.path().join("missing")).is_empty());
        assert_eq!(
            package_id("A.b_c_Microsoft.Winget.Source_8wekyb3d8bbwe"),
            "A.b_c"
        );
        assert_eq!(package_id("A.b_other"), "A.b");
        assert_eq!(package_id("A.b"), "A.b");
    }
}
