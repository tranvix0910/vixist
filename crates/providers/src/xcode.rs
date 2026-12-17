//! Xcode (DerivedData, archives, simulators) and CocoaPods.

use std::path::{Path, PathBuf};

use vixist_core::size::dir_size;
use vixist_core::{Artifact, ArtifactKind, CleanCommand, Provider, Result, Scope};

use crate::util::home_join;

pub struct Xcode;

impl Provider for Xcode {
    fn id(&self) -> &'static str {
        "xcode"
    }

    fn display_name(&self) -> &'static str {
        "Xcode & CocoaPods"
    }

    fn global_locations(&self) -> Vec<PathBuf> {
        let Some(lib) = home_join("Library") else {
            return Vec::new();
        };
        let x = lib.join("Developer/Xcode");
        vec![
            x.join("DerivedData"),
            x.join("Archives"),
            x.join("iOS DeviceSupport"),
            lib.join("Developer/CoreSimulator/Devices"),
            lib.join("Caches/CocoaPods"),
        ]
    }

    fn list_global(&self) -> Result<Vec<Artifact>> {
        Ok(home_join("Library").map_or_else(Vec::new, |l| list(&l)))
    }

    fn native_clean_command(&self, artifact: &Artifact) -> Option<CleanCommand> {
        let (program, args): (&str, &[&str]) = match artifact.name.as_str() {
            // Deleting Devices/ under a running CoreSimulator service corrupts its state.
            SIMULATORS => ("xcrun", &["simctl", "erase", "all"]),
            PODS => ("pod", &["cache", "clean", "--all"]),
            _ => return None,
        };
        Some(CleanCommand {
            program: program.into(),
            args: args.iter().map(|s| s.to_string()).collect(),
        })
    }
}

const SIMULATORS: &str = "simulator devices";
const PODS: &str = "CocoaPods cache";

/// Everything under the user `Library` dir `lib`.
fn list(lib: &Path) -> Vec<Artifact> {
    let x = lib.join("Developer/Xcode");
    let mut out = Vec::new();

    for (name, path) in subdirs(&x.join("DerivedData")) {
        // Per project dirs are `<Project>-<hash>`; skip Xcode's shared *.noindex caches.
        if name.ends_with(".noindex") {
            continue;
        }
        let project = name.rsplit_once('-').map_or(name.as_str(), |(p, _)| p);
        out.push(artifact(
            project,
            None,
            path,
            Scope::Cache,
            ArtifactKind::BuildOutput,
        ));
    }
    for (name, path) in subdirs(&x.join("iOS DeviceSupport")) {
        // `iPhone13,4 26.6.1 (23G83)` or older `16.4 (20E247)`.
        let version = name
            .split_whitespace()
            .find(|w| w.starts_with(|c: char| c.is_ascii_digit()));
        out.push(artifact(
            "iOS DeviceSupport",
            version.map(String::from),
            path,
            Scope::Cache,
            ArtifactKind::Toolchain,
        ));
    }
    for (name, path, kind) in [
        ("Archives", x.join("Archives"), ArtifactKind::Other),
        (
            SIMULATORS,
            lib.join("Developer/CoreSimulator/Devices"),
            ArtifactKind::Toolchain,
        ),
        (PODS, lib.join("Caches/CocoaPods"), ArtifactKind::Cache),
    ] {
        if path.is_dir() {
            let scope = if kind == ArtifactKind::Cache {
                Scope::Cache
            } else {
                Scope::Global
            };
            out.push(artifact(name, None, path, scope, kind));
        }
    }
    out
}

/// Real (non-symlink) subdirectories of `dir`, sorted by name.
fn subdirs(dir: &Path) -> Vec<(String, PathBuf)> {
    let Ok(rd) = std::fs::read_dir(dir) else {
        return Vec::new();
    };
    let mut out: Vec<_> = rd
        .flatten()
        .filter(|e| e.file_type().is_ok_and(|t| t.is_dir()))
        .map(|e| (e.file_name().to_string_lossy().into_owned(), e.path()))
        .collect();
    out.sort();
    out
}

fn artifact(
    name: &str,
    version: Option<String>,
    path: PathBuf,
    scope: Scope,
    kind: ArtifactKind,
) -> Artifact {
    Artifact {
        provider: "xcode".into(),
        name: name.into(),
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
    fn lists_fixture_library() {
        let tmp = tempfile::tempdir().unwrap();
        let lib = tmp.path();
        for d in [
            "Developer/Xcode/DerivedData/My-App-fdotumvhzubszuhezssfboxluqop",
            "Developer/Xcode/DerivedData/SymbolCache.noindex",
            "Developer/Xcode/iOS DeviceSupport/iPhone13,4 26.6.1 (23G83)",
            "Developer/Xcode/Archives/2026-01-01",
            "Developer/CoreSimulator/Devices/ABC",
            "Caches/CocoaPods/Pods",
        ] {
            std::fs::create_dir_all(lib.join(d)).unwrap();
        }
        let a = list(lib);
        let got: Vec<_> = a
            .iter()
            .map(|a| (a.name.as_str(), a.version.as_deref()))
            .collect();
        assert_eq!(
            got,
            [
                ("My-App", None),
                ("iOS DeviceSupport", Some("26.6.1")),
                ("Archives", None),
                (SIMULATORS, None),
                (PODS, None),
            ]
        );
        assert_eq!(a[0].kind, ArtifactKind::BuildOutput);
        assert!(Xcode.native_clean_command(&a[0]).is_none());
        assert_eq!(Xcode.native_clean_command(&a[3]).unwrap().program, "xcrun");
        assert_eq!(Xcode.native_clean_command(&a[4]).unwrap().program, "pod");
    }

    #[test]
    fn empty_library() {
        assert!(list(Path::new("/vixist/missing")).is_empty());
    }
}
