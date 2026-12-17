//! Scoop: installed apps and cache.
//!
//! Reads `<root>/apps/<name>/current/manifest.json` for the version. `current` is a junction
//! to the version dir; it is only read through, never sized or deleted (sizing skips junctions,
//! so the app is counted once via its real version dirs).

use std::path::{Path, PathBuf};

use vixist_core::size::dir_size;
use vixist_core::{Artifact, ArtifactKind, CleanCommand, Provider, Result, Scope};

use crate::util::{env_path, home_join, read_json, subdirs};

pub struct Scoop;

impl Provider for Scoop {
    fn id(&self) -> &'static str {
        "scoop"
    }

    fn display_name(&self) -> &'static str {
        "Scoop"
    }

    fn global_locations(&self) -> Vec<PathBuf> {
        let mut out: Vec<_> = roots().iter().map(|r| r.join("apps")).collect();
        out.extend(cache_dir());
        out
    }

    fn list_global(&self) -> Result<Vec<Artifact>> {
        let mut out: Vec<_> = roots().iter().flat_map(|r| apps(r)).collect();
        out.extend(cache_dir().filter(|c| c.is_dir()).map(|c| cache(&c)));
        Ok(out)
    }

    fn native_clean_command(&self, artifact: &Artifact) -> Option<CleanCommand> {
        let args: Vec<String> = match artifact.scope {
            Scope::Cache => vec!["cache".into(), "rm".into(), "*".into()],
            _ => vec!["uninstall".into(), artifact.name.clone()],
        };
        Some(CleanCommand {
            // Scoop ships `scoop.cmd`/`scoop.ps1` shims only, no `scoop.exe`.
            program: if cfg!(windows) { "scoop.cmd" } else { "scoop" }.into(),
            args,
        })
    }
}

/// User root (SCOOP, else `~/scoop`) and global root (SCOOP_GLOBAL, else `%ProgramData%\scoop`).
pub(crate) fn roots() -> Vec<PathBuf> {
    let user = env_path(&["SCOOP"], || home_join("scoop"));
    let global = env_path(&["SCOOP_GLOBAL"], || {
        std::env::var_os("ProgramData").map(|p| PathBuf::from(p).join("scoop"))
    });
    [user, global].into_iter().flatten().collect()
}

/// SCOOP_CACHE, else `<user root>/cache`.
fn cache_dir() -> Option<PathBuf> {
    env_path(&["SCOOP_CACHE"], || {
        roots().first().map(|r| r.join("cache"))
    })
}

/// One artifact per `<root>/apps/<name>`. Scoop itself (`apps/scoop`) is skipped.
fn apps(root: &Path) -> Vec<Artifact> {
    subdirs(&root.join("apps"))
        .into_iter()
        .filter(|(name, _)| name != "scoop")
        .map(|(name, path)| {
            let version = read_json(&path.join("current").join("manifest.json"))
                .ok()
                .and_then(|m| m["version"].as_str().map(String::from));
            Artifact {
                provider: "scoop".into(),
                name,
                version,
                size: dir_size(&path).bytes,
                path,
                scope: Scope::Global,
                kind: ArtifactKind::Package,
                last_used: None,
                stale: false,
                safety: Default::default(),
                safety_reason: String::new(),
            }
        })
        .collect()
}

fn cache(path: &Path) -> Artifact {
    Artifact {
        provider: "scoop".into(),
        name: "download cache".into(),
        version: None,
        path: path.to_path_buf(),
        scope: Scope::Cache,
        kind: ArtifactKind::Cache,
        size: dir_size(path).bytes,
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
    fn lists_fixture_apps() {
        let tmp = tempfile::tempdir().unwrap();
        let root = tmp.path();
        // A real install has `current` as a junction; a plain dir is enough for parsing.
        let cur = root.join("apps/ripgrep/current");
        std::fs::create_dir_all(&cur).unwrap();
        std::fs::write(cur.join("manifest.json"), r#"{"version":"14.1.0"}"#).unwrap();
        std::fs::create_dir_all(root.join("apps/broken")).unwrap();
        std::fs::create_dir_all(root.join("apps/scoop/current")).unwrap();

        let a = apps(root);
        let got: Vec<_> = a
            .iter()
            .map(|a| (a.name.as_str(), a.version.as_deref()))
            .collect();
        assert_eq!(got, [("broken", None), ("ripgrep", Some("14.1.0"))]);
        assert_eq!(
            Scoop.native_clean_command(&a[1]).unwrap().args,
            ["uninstall", "ripgrep"]
        );
        let c = cache(&root.join("cache"));
        assert_eq!(
            Scoop.native_clean_command(&c).unwrap().args,
            ["cache", "rm", "*"]
        );
    }
}
