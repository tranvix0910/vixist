use std::path::PathBuf;
use std::time::SystemTime;

use serde::{Deserialize, Serialize};

use crate::safety::Safety;

/// Where an artifact lives.
///
/// JSON: `{"type":"global"}`, `{"type":"cache"}`, `{"type":"project","path":"/abs/project"}`.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(tag = "type", content = "path", rename_all = "snake_case")]
pub enum Scope {
    /// Globally installed package or toolchain (e.g. npm global root, rustup toolchain).
    Global,
    /// Package manager cache (e.g. `~/.npm/_cacache`). Safe to remove, it is re-downloaded.
    Cache,
    /// Artifact inside a project; holds the project directory.
    Project(PathBuf),
}

/// What kind of thing an artifact is. JSON: snake_case string, e.g. `"build_output"`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ArtifactKind {
    /// An installed package (global npm package, brew formula, ...).
    Package,
    /// Installed project dependencies (`node_modules`, `.venv`, `.terraform`).
    Dependencies,
    /// Download or build cache.
    Cache,
    /// Compiler output (`target/`, `build/`, `__pycache__`, DerivedData).
    BuildOutput,
    /// Toolchain or SDK (rustup toolchain, Xcode simulator runtime).
    Toolchain,
    Other,
}

/// One thing on disk that Vixist reports and can clean.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Artifact {
    /// Provider id, matches [`crate::Provider::id`] (e.g. `"npm"`).
    pub provider: String,
    /// Human readable name (package name, or artifact dir name like `node_modules`).
    pub name: String,
    pub version: Option<String>,
    /// Absolute path of the artifact. This is the only path clean may remove.
    pub path: PathBuf,
    pub scope: Scope,
    pub kind: ArtifactKind,
    /// On-disk size in bytes, hardlinks counted once.
    pub size: u64,
    /// Last time the artifact or its project was used. JSON: unix seconds or null.
    #[serde(with = "unix_secs")]
    pub last_used: Option<SystemTime>,
    /// Set by [`crate::stale::mark_stale`].
    #[serde(default)]
    pub stale: bool,
    /// Set by [`crate::safety::rate`].
    #[serde(default)]
    pub safety: Safety,
    /// One plain line explaining [`Artifact::safety`], e.g. "Rebuilt by cargo build".
    #[serde(default)]
    pub safety_reason: String,
}

mod unix_secs {
    use std::time::{Duration, SystemTime, UNIX_EPOCH};

    use serde::{Deserialize, Deserializer, Serializer};

    pub fn serialize<S: Serializer>(t: &Option<SystemTime>, s: S) -> Result<S::Ok, S::Error> {
        let secs = t
            .and_then(|t| t.duration_since(UNIX_EPOCH).ok())
            .map(|d| d.as_secs());
        match secs {
            Some(v) => s.serialize_some(&v),
            None => s.serialize_none(),
        }
    }

    pub fn deserialize<'de, D: Deserializer<'de>>(d: D) -> Result<Option<SystemTime>, D::Error> {
        let secs = Option::<u64>::deserialize(d)?;
        Ok(secs.map(|v| UNIX_EPOCH + Duration::from_secs(v)))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::{Duration, UNIX_EPOCH};

    fn sample() -> Artifact {
        Artifact {
            provider: "npm".into(),
            name: "node_modules".into(),
            version: None,
            path: PathBuf::from("/p/app/node_modules"),
            scope: Scope::Project(PathBuf::from("/p/app")),
            kind: ArtifactKind::Dependencies,
            size: 42,
            last_used: Some(UNIX_EPOCH + Duration::from_secs(1_700_000_000)),
            stale: false,
            safety: Default::default(),
            safety_reason: String::new(),
        }
    }

    #[test]
    fn artifact_json_shape() {
        let v = serde_json::to_value(sample()).unwrap();
        assert_eq!(v["scope"]["type"], "project");
        assert_eq!(v["scope"]["path"], "/p/app");
        assert_eq!(v["kind"], "dependencies");
        assert_eq!(v["last_used"], 1_700_000_000u64);
        assert_eq!(serde_json::to_value(Scope::Cache).unwrap()["type"], "cache");
    }

    #[test]
    fn artifact_json_roundtrip() {
        let a = sample();
        let back: Artifact = serde_json::from_str(&serde_json::to_string(&a).unwrap()).unwrap();
        assert_eq!(a, back);
        let none = Artifact {
            last_used: None,
            ..a
        };
        let back: Artifact = serde_json::from_str(&serde_json::to_string(&none).unwrap()).unwrap();
        assert_eq!(back.last_used, None);
    }
}
