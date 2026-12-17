//! Homebrew: installed formulae, casks and the download cache.
//!
//! Reads `<prefix>/Cellar/<name>/<version>` and `<prefix>/Caskroom/<name>/<version>` directly
//! instead of calling `brew`. One artifact per formula or cask, covering all its versions.
//! A cask's size is its Caskroom dir only; the app it installed (e.g. in /Applications)
//! is not counted.

use std::path::{Path, PathBuf};

use vixist_core::size::dir_size;
use vixist_core::{Artifact, ArtifactKind, CleanCommand, Provider, Result, Scope};

use crate::util::{env_path, home_join};

pub struct Homebrew;

impl Provider for Homebrew {
    fn id(&self) -> &'static str {
        "homebrew"
    }

    fn display_name(&self) -> &'static str {
        "Homebrew"
    }

    fn global_locations(&self) -> Vec<PathBuf> {
        let mut out: Vec<_> = prefix()
            .map(|p| vec![p.join("Cellar"), p.join("Caskroom")])
            .unwrap_or_default();
        out.extend(cache_dir());
        out
    }

    fn list_global(&self) -> Result<Vec<Artifact>> {
        Ok(list(prefix().as_deref(), cache_dir().as_deref()))
    }

    fn native_clean_command(&self, artifact: &Artifact) -> Option<CleanCommand> {
        let args: Vec<String> = match (&artifact.scope, artifact.path.parent()?.file_name()) {
            (Scope::Cache, _) => vec!["cleanup".into()],
            (_, Some(d)) if d == "Cellar" => {
                vec![
                    "uninstall".into(),
                    "--formula".into(),
                    artifact.name.clone(),
                ]
            }
            (_, Some(d)) if d == "Caskroom" => {
                vec!["uninstall".into(), "--cask".into(), artifact.name.clone()]
            }
            _ => return None,
        };
        Some(CleanCommand {
            program: "brew".into(),
            args,
        })
    }
}

/// HOMEBREW_PREFIX, else `/opt/homebrew` (Apple Silicon) or `/usr/local` (Intel), if it has a Cellar.
fn prefix() -> Option<PathBuf> {
    env_path(&["HOMEBREW_PREFIX"], || {
        ["/opt/homebrew", "/usr/local"]
            .iter()
            .map(PathBuf::from)
            .find(|p| p.join("Cellar").is_dir())
    })
}

/// HOMEBREW_CACHE, else `~/Library/Caches/Homebrew`.
fn cache_dir() -> Option<PathBuf> {
    env_path(&["HOMEBREW_CACHE"], || home_join("Library/Caches/Homebrew"))
}

fn list(prefix: Option<&Path>, cache: Option<&Path>) -> Vec<Artifact> {
    let mut out = Vec::new();
    if let Some(p) = prefix {
        out.extend(packages(&p.join("Cellar")));
        out.extend(packages(&p.join("Caskroom")));
    }
    if let Some(c) = cache.filter(|c| c.is_dir()) {
        out.push(artifact(
            "download cache".into(),
            None,
            c.to_path_buf(),
            Scope::Cache,
            ArtifactKind::Cache,
        ));
    }
    out
}

/// `<root>/<name>/<version>` entries, newest version reported.
fn packages(root: &Path) -> Vec<Artifact> {
    subdirs(root)
        .into_iter()
        .map(|(name, path)| {
            let version = subdirs(&path)
                .into_iter()
                .map(|(v, _)| v)
                .max_by_key(|v| version_key(v));
            artifact(name, version, path, Scope::Global, ArtifactKind::Package)
        })
        .collect()
}

/// Numeric parts compare as numbers, so `2.10.1` > `2.9.0`; `1.7_1` > `1.7`.
fn version_key(v: &str) -> Vec<u64> {
    v.split(|c: char| !c.is_ascii_digit())
        .filter(|s| !s.is_empty())
        .map(|s| s.parse().unwrap_or(u64::MAX))
        .collect()
}

/// Real (non-symlink), non-hidden subdirectories of `dir`, sorted by name.
fn subdirs(dir: &Path) -> Vec<(String, PathBuf)> {
    let Ok(rd) = std::fs::read_dir(dir) else {
        return Vec::new();
    };
    let mut out: Vec<_> = rd
        .flatten()
        .filter(|e| e.file_type().is_ok_and(|t| t.is_dir()))
        .map(|e| (e.file_name().to_string_lossy().into_owned(), e.path()))
        .filter(|(n, _)| !n.starts_with('.'))
        .collect();
    out.sort();
    out
}

fn artifact(
    name: String,
    version: Option<String>,
    path: PathBuf,
    scope: Scope,
    kind: ArtifactKind,
) -> Artifact {
    Artifact {
        provider: "homebrew".into(),
        name,
        version,
        size: dir_size(&path).bytes,
        path,
        scope,
        kind,
        last_used: None,
        stale: false,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn lists_fixture_prefix() {
        let tmp = tempfile::tempdir().unwrap();
        let p = tmp.path();
        for d in [
            "Cellar/awscli/2.9.0",
            "Cellar/awscli/2.10.1",
            "Cellar/jq/1.7",
            "Caskroom/drawio/24.0",
            "Caskroom/drawio/.metadata",
            "cache/downloads",
        ] {
            std::fs::create_dir_all(p.join(d)).unwrap();
        }
        let a = list(Some(p), Some(&p.join("cache")));
        let got: Vec<_> = a
            .iter()
            .map(|a| (a.name.as_str(), a.version.as_deref()))
            .collect();
        assert_eq!(
            got,
            [
                ("awscli", Some("2.10.1")),
                ("jq", Some("1.7")),
                ("drawio", Some("24.0")),
                ("download cache", None),
            ]
        );
        let cmd = |i: usize| Homebrew.native_clean_command(&a[i]).unwrap().args.join(" ");
        assert_eq!(cmd(0), "uninstall --formula awscli");
        assert_eq!(cmd(2), "uninstall --cask drawio");
        assert_eq!(cmd(3), "cleanup");
    }

    #[test]
    fn missing_prefix_is_empty() {
        assert!(list(Some(Path::new("/vixist/missing")), None).is_empty());
    }
}
