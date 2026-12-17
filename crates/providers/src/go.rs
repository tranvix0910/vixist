//! Go: module cache (GOMODCACHE) and build cache (GOCACHE).

use std::ffi::OsString;
use std::path::{Path, PathBuf};

use vixist_core::size::dir_size;
use vixist_core::{Artifact, ArtifactKind, CleanCommand, Provider, Result, Scope};

use crate::util::env_path;

pub struct Go;

impl Provider for Go {
    fn id(&self) -> &'static str {
        "go"
    }

    fn display_name(&self) -> &'static str {
        "Go"
    }

    fn global_locations(&self) -> Vec<PathBuf> {
        [mod_cache(), build_cache()].into_iter().flatten().collect()
    }

    fn list_global(&self) -> Result<Vec<Artifact>> {
        Ok(artifacts(mod_cache(), build_cache()))
    }

    fn native_clean_command(&self, artifact: &Artifact) -> Option<CleanCommand> {
        let flag = match artifact.name.as_str() {
            MOD => "-modcache",
            BUILD => "-cache",
            _ => return None,
        };
        Some(CleanCommand {
            program: "go".into(),
            args: vec!["clean".into(), flag.into()],
        })
    }
}

const MOD: &str = "module cache";
const BUILD: &str = "build cache";

/// GOMODCACHE, else the first GOPATH entry + `pkg/mod`, else `~/go/pkg/mod`.
fn mod_cache() -> Option<PathBuf> {
    env_path(&["GOMODCACHE"], || {
        gopath_mod(std::env::var_os("GOPATH"), dirs::home_dir())
    })
}

fn gopath_mod(gopath: Option<OsString>, home: Option<PathBuf>) -> Option<PathBuf> {
    let first = gopath.and_then(|g| std::env::split_paths(&g).find(|p| !p.as_os_str().is_empty()));
    first
        .or_else(|| home.map(|h| h.join("go")))
        .map(|p| p.join("pkg").join("mod"))
}

/// GOCACHE (unless `off`), else the OS cache dir + `go-build`
/// (`~/Library/Caches/go-build`, `%LOCALAPPDATA%\go-build`, `~/.cache/go-build`).
fn build_cache() -> Option<PathBuf> {
    env_path(&["GOCACHE"], || {
        dirs::cache_dir().map(|c| c.join("go-build"))
    })
    .filter(|p| p.as_os_str() != "off")
}

fn artifacts(mod_cache: Option<PathBuf>, build_cache: Option<PathBuf>) -> Vec<Artifact> {
    [(MOD, mod_cache), (BUILD, build_cache)]
        .into_iter()
        .filter_map(|(name, p)| Some((name, p?)))
        .filter(|(_, p)| p.is_dir())
        .map(|(name, path)| cache_artifact(name, &path))
        .collect()
}

fn cache_artifact(name: &str, path: &Path) -> Artifact {
    Artifact {
        provider: "go".into(),
        name: name.into(),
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
    fn gopath_resolution() {
        let home = Some(PathBuf::from("/h"));
        assert_eq!(
            gopath_mod(None, home.clone()),
            Some(PathBuf::from("/h/go/pkg/mod"))
        );
        let list = std::env::join_paths(["/a", "/b"]).unwrap();
        assert_eq!(
            gopath_mod(Some(list), home),
            Some(Path::new("/a").join("pkg").join("mod"))
        );
        assert_eq!(gopath_mod(None, None), None);
    }

    #[test]
    fn lists_existing_caches_only() {
        let dir = tempfile::tempdir().unwrap();
        let m = dir.path().join("pkg/mod");
        std::fs::create_dir_all(m.join("cache")).unwrap();
        let a = artifacts(Some(m.clone()), Some(dir.path().join("missing")));
        assert_eq!(a.len(), 1);
        assert_eq!(a[0].path, m);
        let cmd = Go.native_clean_command(&a[0]).unwrap();
        assert_eq!(cmd.args, ["clean", "-modcache"]);
    }
}
