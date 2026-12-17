//! Chocolatey: installed packages and cache.
//!
//! Reads `<ChocolateyInstall>/lib/<id>/<id>.nuspec` for id and version. Size is the `lib/<id>`
//! dir only: files a package installer put elsewhere (Program Files) are not counted.

use std::path::{Path, PathBuf};

use vixist_core::size::dir_size;
use vixist_core::{Artifact, ArtifactKind, CleanCommand, Provider, Result, Scope};

use crate::util::{env_path, subdirs};

pub struct Chocolatey;

impl Provider for Chocolatey {
    fn id(&self) -> &'static str {
        "chocolatey"
    }

    fn display_name(&self) -> &'static str {
        "Chocolatey"
    }

    fn global_locations(&self) -> Vec<PathBuf> {
        [root().map(|r| r.join("lib")), cache_dir()]
            .into_iter()
            .flatten()
            .collect()
    }

    fn list_global(&self) -> Result<Vec<Artifact>> {
        let mut out = root().map_or_else(Vec::new, |r| packages(&r));
        if let Some(c) = cache_dir().filter(|c| c.is_dir()) {
            out.push(artifact(
                "download cache".into(),
                None,
                c,
                Scope::Cache,
                ArtifactKind::Cache,
            ));
        }
        Ok(out)
    }

    fn native_clean_command(&self, artifact: &Artifact) -> Option<CleanCommand> {
        // The cache has no choco command; deleting the dir is the clean.
        (artifact.scope == Scope::Global).then(|| CleanCommand {
            program: "choco".into(),
            args: vec!["uninstall".into(), artifact.name.clone(), "-y".into()],
        })
    }
}

/// ChocolateyInstall, else `%ProgramData%\chocolatey`.
fn root() -> Option<PathBuf> {
    env_path(&["ChocolateyInstall"], || {
        std::env::var_os("ProgramData").map(|p| PathBuf::from(p).join("chocolatey"))
    })
}

/// Chocolatey's default download cache: `%TEMP%\chocolatey`.
fn cache_dir() -> Option<PathBuf> {
    Some(std::env::temp_dir().join("chocolatey"))
}

/// One artifact per `<root>/lib/<id>` that holds a nuspec.
fn packages(root: &Path) -> Vec<Artifact> {
    subdirs(&root.join("lib"))
        .into_iter()
        .filter_map(|(dir, path)| {
            let xml = std::fs::read_to_string(path.join(format!("{dir}.nuspec"))).ok()?;
            let id = tag(&xml, "id").unwrap_or(&dir).to_string();
            let version = tag(&xml, "version").map(String::from);
            Some(artifact(
                id,
                version,
                path,
                Scope::Global,
                ArtifactKind::Package,
            ))
        })
        .collect()
}

/// Text of the first `<name>...</name>` element. Enough for nuspec metadata.
fn tag<'a>(xml: &'a str, name: &str) -> Option<&'a str> {
    let start = xml.find(&format!("<{name}>"))? + name.len() + 2;
    let len = xml[start..].find(&format!("</{name}>"))?;
    Some(xml[start..start + len].trim()).filter(|s| !s.is_empty())
}

fn artifact(
    name: String,
    version: Option<String>,
    path: PathBuf,
    scope: Scope,
    kind: ArtifactKind,
) -> Artifact {
    Artifact {
        provider: "chocolatey".into(),
        name,
        version,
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

    const NUSPEC: &str = r#"<?xml version="1.0" encoding="utf-8"?>
<package xmlns="http://schemas.microsoft.com/packaging/2015/06/nuspec.xsd">
  <metadata>
    <id>git.install</id>
    <version>2.47.1</version>
    <title>Git (Install)</title>
  </metadata>
</package>"#;

    #[test]
    fn lists_fixture_lib() {
        let tmp = tempfile::tempdir().unwrap();
        let lib = tmp.path().join("lib");
        std::fs::create_dir_all(lib.join("git.install")).unwrap();
        std::fs::write(lib.join("git.install/git.install.nuspec"), NUSPEC).unwrap();
        std::fs::create_dir_all(lib.join("no-nuspec")).unwrap();

        let a = packages(tmp.path());
        assert_eq!(a.len(), 1);
        assert_eq!(a[0].name, "git.install");
        assert_eq!(a[0].version.as_deref(), Some("2.47.1"));
        assert_eq!(
            Chocolatey.native_clean_command(&a[0]).unwrap().args,
            ["uninstall", "git.install", "-y"]
        );
    }

    #[test]
    fn tag_parsing() {
        assert_eq!(tag(NUSPEC, "title"), Some("Git (Install)"));
        assert_eq!(tag(NUSPEC, "missing"), None);
        assert_eq!(tag("<id> </id>", "id"), None);
    }
}
