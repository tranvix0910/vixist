//! Java: Maven (~/.m2) and Gradle caches, project build outputs.

use std::path::{Path, PathBuf};

use vixist_core::size::dir_size;
use vixist_core::{Artifact, ArtifactKind, DirEntryInfo, ProjectHit, Provider, Result, Scope};

use crate::util::{env_path, has_dir, has_file, home_join};

pub struct Java;

impl Provider for Java {
    fn id(&self) -> &'static str {
        "java"
    }

    fn display_name(&self) -> &'static str {
        "Java (Maven, Gradle)"
    }

    fn global_locations(&self) -> Vec<PathBuf> {
        locations(home_join(".m2"), gradle_home())
            .into_iter()
            .map(|(_, p)| p)
            .collect()
    }

    fn list_global(&self) -> Result<Vec<Artifact>> {
        Ok(list(locations(home_join(".m2"), gradle_home())))
    }

    fn detect_project(&self, dir: &Path, entries: &[DirEntryInfo]) -> Option<Vec<ProjectHit>> {
        let maven = has_file(entries, "pom.xml");
        let gradle = [
            "build.gradle",
            "build.gradle.kts",
            "settings.gradle",
            "settings.gradle.kts",
        ]
        .iter()
        .any(|f| has_file(entries, f));
        if !maven && !gradle {
            return None;
        }
        // Maven writes target/, Gradle build/; a Maven repo's build/ is often scripts.
        let mut dirs = Vec::new();
        if maven
            && MAVEN_MARKERS
                .iter()
                .any(|m| dir.join("target").join(m).exists())
        {
            dirs.push("target");
        }
        if gradle {
            dirs.extend(["build", ".gradle"]);
        }
        let hits: Vec<_> = dirs
            .into_iter()
            .filter(|d| has_dir(entries, d))
            .map(|d| ProjectHit {
                path: dir.join(d),
                name: d.into(),
                kind: if d == ".gradle" {
                    ArtifactKind::Cache
                } else {
                    ArtifactKind::BuildOutput
                },
                version: None,
            })
            .collect();
        (!hits.is_empty()).then_some(hits)
    }
}

/// Files Maven writes into `target/`; without one, `target/` may be a user folder.
const MAVEN_MARKERS: &[&str] = &["maven-status", "classes", "maven-archiver"];

/// GRADLE_USER_HOME, else `~/.gradle`.
fn gradle_home() -> Option<PathBuf> {
    env_path(&["GRADLE_USER_HOME"], || home_join(".gradle"))
}

fn list(locations: Vec<(&'static str, PathBuf)>) -> Vec<Artifact> {
    locations
        .into_iter()
        .filter(|(_, p)| p.is_dir())
        .map(|(name, path)| Artifact {
            provider: "java".into(),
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

fn locations(m2: Option<PathBuf>, gradle: Option<PathBuf>) -> Vec<(&'static str, PathBuf)> {
    let mut out = Vec::new();
    if let Some(m2) = m2 {
        out.push(("maven repository", m2.join("repository")));
    }
    if let Some(g) = gradle {
        out.push(("gradle caches", g.join("caches")));
        out.push(("gradle wrapper dists", g.join("wrapper").join("dists")));
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn entries(files: &[&str], dirs: &[&str]) -> Vec<DirEntryInfo> {
        let f = files.iter().map(|n| DirEntryInfo {
            name: n.to_string(),
            is_dir: false,
        });
        let d = dirs.iter().map(|n| DirEntryInfo {
            name: n.to_string(),
            is_dir: true,
        });
        f.chain(d).collect()
    }

    fn names(hits: Option<Vec<ProjectHit>>) -> Vec<String> {
        hits.unwrap_or_default()
            .into_iter()
            .map(|h| h.name)
            .collect()
    }

    #[test]
    fn detects_maven_and_gradle_outputs() {
        let tmp = tempfile::tempdir().unwrap();
        let dir = tmp.path();
        let all = ["build", "target", ".gradle", "src"];
        // Maven: target/ only with a Maven marker, never build/.
        assert!(Java
            .detect_project(dir, &entries(&["pom.xml"], &all))
            .is_none());
        std::fs::create_dir_all(dir.join("target/maven-status")).unwrap();
        assert_eq!(
            names(Java.detect_project(dir, &entries(&["pom.xml"], &all))),
            ["target"]
        );
        assert_eq!(
            names(Java.detect_project(dir, &entries(&["build.gradle.kts"], &all))),
            ["build", ".gradle"]
        );
        // A bare build/ or target/ is not ours.
        assert!(Java
            .detect_project(dir, &entries(&["Cargo.toml"], &all))
            .is_none());
        assert!(Java
            .detect_project(dir, &entries(&["pom.xml"], &["src"]))
            .is_none());
    }

    #[test]
    fn lists_fixture_caches() {
        let tmp = tempfile::tempdir().unwrap();
        let m2 = tmp.path().join(".m2");
        let g = tmp.path().join(".gradle");
        std::fs::create_dir_all(m2.join("repository/org")).unwrap();
        std::fs::create_dir_all(g.join("wrapper/dists")).unwrap();
        let found: Vec<_> = list(locations(Some(m2), Some(g)))
            .into_iter()
            .map(|a| a.name)
            .collect();
        assert_eq!(found, ["maven repository", "gradle wrapper dists"]);
    }
}
