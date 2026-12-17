//! Rust: target/ dirs, cargo home (registry, git) and rustup toolchains.

use std::path::{Path, PathBuf};

use vixist_core::size::dir_size;
use vixist_core::{
    Artifact, ArtifactKind, CleanCommand, DirEntryInfo, ProjectHit, Provider, Result, Scope,
};

use crate::terraform::subdirs;
use crate::util::{env_path, has_dir, has_file, home_join, read_json};

pub struct Cargo;

impl Provider for Cargo {
    fn id(&self) -> &'static str {
        "cargo"
    }

    fn display_name(&self) -> &'static str {
        "Rust"
    }

    fn global_locations(&self) -> Vec<PathBuf> {
        [cargo_home(), rustup_home()]
            .into_iter()
            .flatten()
            .collect()
    }

    fn list_global(&self) -> Result<Vec<Artifact>> {
        let mut out = cargo_home()
            .map(|h| list_cargo_home(&h))
            .unwrap_or_default();
        out.extend(
            rustup_home()
                .map(|h| list_toolchains(&h))
                .unwrap_or_default(),
        );
        Ok(out)
    }

    fn native_clean_command(&self, a: &Artifact) -> Option<CleanCommand> {
        let (program, args) = match a.kind {
            ArtifactKind::Toolchain => ("rustup", vec!["toolchain", "uninstall", &a.name]),
            ArtifactKind::Package => ("cargo", vec!["uninstall", &a.name]),
            _ => return None,
        };
        Some(CleanCommand {
            program: program.into(),
            args: args.into_iter().map(String::from).collect(),
        })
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

fn cargo_home() -> Option<PathBuf> {
    env_path(&["CARGO_HOME"], || home_join(".cargo"))
}

fn rustup_home() -> Option<PathBuf> {
    env_path(&["RUSTUP_HOME"], || home_join(".rustup"))
}

fn artifact(name: &str, version: Option<String>, path: PathBuf, kind: ArtifactKind) -> Artifact {
    let scope = match kind {
        ArtifactKind::Cache => Scope::Cache,
        _ => Scope::Global,
    };
    Artifact {
        provider: "cargo".into(),
        name: name.into(),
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

/// Registry caches, git checkouts, and binaries installed with `cargo install`.
fn list_cargo_home(home: &Path) -> Vec<Artifact> {
    // Join one component at a time: a "registry/src" literal keeps its `/` on Windows,
    // giving `C:\Users\x\.cargo\registry/src`, which Explorer and the Trash API reject.
    let mut out: Vec<_> = [
        ("registry/cache", &["registry", "cache"][..]),
        ("registry/src", &["registry", "src"]),
        ("git", &["git"]),
    ]
    .into_iter()
    .map(|(rel, parts)| (rel, parts.iter().fold(home.to_path_buf(), |p, c| p.join(c))))
    .filter(|(_, p)| p.symlink_metadata().is_ok_and(|m| m.is_dir()))
    .map(|(rel, p)| artifact(rel, None, p, ArtifactKind::Cache))
    .collect();

    // Only bins listed in .crates2.json: bin/ also holds rustup's proxies (cargo, rustc).
    let Ok(json) = read_json(&home.join(".crates2.json")) else {
        return out;
    };
    let Some(installs) = json["installs"].as_object() else {
        return out;
    };
    for (key, info) in installs {
        // Key: "<name> <version> (<source>)".
        let mut parts = key.split(' ');
        let (Some(name), version) = (parts.next(), parts.next()) else {
            continue;
        };
        for bin in info["bins"].as_array().into_iter().flatten() {
            let Some(bin) = bin.as_str() else { continue };
            let path = home.join("bin").join(bin);
            if path.symlink_metadata().is_ok_and(|m| m.is_file()) {
                let v = version.map(String::from);
                out.push(artifact(name, v, path, ArtifactKind::Package));
            }
        }
    }
    out
}

/// One artifact per dir in `<rustup home>/toolchains`.
fn list_toolchains(rustup: &Path) -> Vec<Artifact> {
    subdirs(&rustup.join("toolchains"))
        .into_iter()
        .map(|p| {
            let name = p.file_name().unwrap().to_string_lossy().into_owned();
            artifact(&name, None, p, ArtifactKind::Toolchain)
        })
        .collect()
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

    #[test]
    fn lists_cargo_home() {
        let tmp = tempfile::tempdir().unwrap();
        let h = tmp.path();
        fs::create_dir_all(h.join("registry/cache/index.crates.io-x")).unwrap();
        fs::create_dir_all(h.join("git/checkouts")).unwrap();
        fs::create_dir_all(h.join("bin")).unwrap();
        fs::write(h.join("bin/rg"), "").unwrap();
        fs::write(h.join("bin/cargo"), "").unwrap(); // rustup proxy, not listed
        fs::write(
            h.join(".crates2.json"),
            r#"{"installs":{"ripgrep 14.1.0 (registry+https://x)":{"bins":["rg","gone"]}}}"#,
        )
        .unwrap();

        let got: Vec<_> = list_cargo_home(h)
            .into_iter()
            .map(|a| (a.name, a.version, a.kind, a.path))
            .collect();
        assert_eq!(
            got,
            [
                (
                    "registry/cache".into(),
                    None,
                    ArtifactKind::Cache,
                    h.join("registry").join("cache")
                ),
                ("git".into(), None, ArtifactKind::Cache, h.join("git")),
                (
                    "ripgrep".into(),
                    Some("14.1.0".into()),
                    ArtifactKind::Package,
                    h.join("bin/rg")
                ),
            ]
        );
        assert!(list_cargo_home(&h.join("missing")).is_empty());
    }

    #[test]
    fn cargo_home_paths_use_native_separators() {
        let tmp = tempfile::tempdir().unwrap();
        let h = tmp.path();
        fs::create_dir_all(h.join("registry").join("cache")).unwrap();
        fs::create_dir_all(h.join("registry").join("src")).unwrap();
        for a in list_cargo_home(h) {
            let rel = a.path.strip_prefix(h).unwrap();
            // Every component is a real component, so no literal `/` survives on Windows.
            assert!(rel
                .components()
                .all(|c| !c.as_os_str().to_string_lossy().contains('/')));
        }
    }

    #[test]
    fn lists_toolchains_with_native_clean() {
        let tmp = tempfile::tempdir().unwrap();
        let tc = "stable-aarch64-apple-darwin";
        fs::create_dir_all(tmp.path().join("toolchains").join(tc).join("bin")).unwrap();
        let list = list_toolchains(tmp.path());
        assert_eq!(list.len(), 1);
        assert_eq!(list[0].name, tc);
        assert_eq!(list[0].scope, Scope::Global);
        let cmd = Cargo.native_clean_command(&list[0]).unwrap();
        assert_eq!(cmd.program, "rustup");
        assert_eq!(cmd.args, ["toolchain", "uninstall", tc]);
    }

    #[test]
    fn rustup_home_env_override_wins() {
        // Only this test touches RUSTUP_HOME (tests never call cargo or rustup).
        let old = std::env::var_os("RUSTUP_HOME");
        std::env::set_var("RUSTUP_HOME", "/tmp/vixist-rustup");
        assert_eq!(rustup_home(), Some(PathBuf::from("/tmp/vixist-rustup")));
        match old {
            Some(v) => std::env::set_var("RUSTUP_HOME", v),
            None => std::env::remove_var("RUSTUP_HOME"),
        }
    }
}
