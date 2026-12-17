//! User settings, stored as JSON in the app config dir (issue #27).

use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use crate::{Error, Result};

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum DeleteMode {
    #[default]
    Trash,
    Permanent,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Theme {
    #[default]
    System,
    Light,
    Dark,
}

/// Persisted user settings. Unknown or missing fields fall back to defaults.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Settings {
    /// Folders scanned for projects. Default: the home directory.
    pub scan_roots: Vec<PathBuf>,
    /// Directory names or absolute paths skipped while scanning.
    pub ignore: Vec<String>,
    /// Projects untouched for this many days are flagged stale.
    pub stale_days: u64,
    /// Globs or folders that always rate `Keep` (`~/` is home, `*` and `?` wildcards).
    pub protected_paths: Vec<String>,
    pub delete_mode: DeleteMode,
    pub theme: Theme,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            scan_roots: dirs::home_dir().into_iter().collect(),
            ignore: Vec::new(),
            stale_days: 90,
            protected_paths: Vec::new(),
            delete_mode: DeleteMode::Trash,
            theme: Theme::System,
        }
    }
}

impl Settings {
    /// Default file: `<config dir>/vixist/settings.json` (`VIXIST_CONFIG_DIR` overrides the dir).
    pub fn default_path() -> Option<PathBuf> {
        let dir = std::env::var_os("VIXIST_CONFIG_DIR")
            .map(PathBuf::from)
            .or_else(|| dirs::config_dir().map(|d| d.join("vixist")))?;
        Some(dir.join("settings.json"))
    }

    /// Load from `path`; a missing file yields defaults.
    pub fn load(path: &Path) -> Result<Self> {
        match std::fs::read(path) {
            Ok(bytes) => Ok(serde_json::from_slice(&bytes)?),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(Self::default()),
            Err(source) => Err(Error::IoAt {
                path: path.to_path_buf(),
                source,
            }),
        }
    }

    /// Write to `path`, creating parent directories.
    pub fn save(&self, path: &Path) -> Result<()> {
        let io = |source| Error::IoAt {
            path: path.to_path_buf(),
            source,
        };
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent).map_err(io)?;
        }
        std::fs::write(path, serde_json::to_vec_pretty(self)?).map_err(io)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn load_missing_then_roundtrip() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("sub/settings.json");
        assert_eq!(Settings::load(&path).unwrap(), Settings::default());

        let s = Settings {
            stale_days: 7,
            theme: Theme::Dark,
            ignore: vec!["vendor".into()],
            ..Settings::default()
        };
        s.save(&path).unwrap();
        assert_eq!(Settings::load(&path).unwrap(), s);
    }

    #[test]
    fn partial_json_uses_defaults() {
        let s: Settings = serde_json::from_str(r#"{"stale_days": 30}"#).unwrap();
        assert_eq!(s.stale_days, 30);
        assert_eq!(s.delete_mode, DeleteMode::Trash);
    }
}
