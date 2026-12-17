//! Helpers shared by providers.

use std::path::{Path, PathBuf};

use vixist_core::{DirEntryInfo, Error, Result};

/// First set, non-empty env var in `vars` as a path, else `fallback`.
/// Use it so env overrides (`NPM_CONFIG_CACHE`, `CARGO_HOME`, ...) always win.
pub fn env_path(vars: &[&str], fallback: impl FnOnce() -> Option<PathBuf>) -> Option<PathBuf> {
    vars.iter()
        .filter_map(std::env::var_os)
        .find(|v| !v.is_empty())
        .map(PathBuf::from)
        .or_else(fallback)
}

/// `rel` joined to the home directory.
pub fn home_join(rel: impl AsRef<Path>) -> Option<PathBuf> {
    dirs::home_dir().map(|h| h.join(rel))
}

/// Parse a JSON file.
pub fn read_json(path: &Path) -> Result<serde_json::Value> {
    let bytes = std::fs::read(path).map_err(|source| Error::IoAt {
        path: path.to_path_buf(),
        source,
    })?;
    Ok(serde_json::from_slice(&bytes)?)
}

/// True if `entries` has a file (not a dir) named `name`.
pub fn has_file(entries: &[DirEntryInfo], name: &str) -> bool {
    entries.iter().any(|e| !e.is_dir && e.name == name)
}

/// True if `entries` has a directory named `name`.
pub fn has_dir(entries: &[DirEntryInfo], name: &str) -> bool {
    entries.iter().any(|e| e.is_dir && e.name == name)
}

/// Real (non-symlink, non-junction) subdirectories of `dir` as (name, path), sorted by name.
/// A missing or unreadable `dir` gives an empty list.
pub fn subdirs(dir: &Path) -> Vec<(String, PathBuf)> {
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn env_path_falls_back_when_unset() {
        let p = env_path(&["VIXIST_TEST_SURELY_UNSET_VAR"], || {
            Some(PathBuf::from("/fb"))
        });
        assert_eq!(p, Some(PathBuf::from("/fb")));
    }

    #[test]
    fn read_json_and_entries() {
        let dir = tempfile::tempdir().unwrap();
        let f = dir.path().join("package.json");
        std::fs::write(&f, r#"{"name":"x"}"#).unwrap();
        assert_eq!(read_json(&f).unwrap()["name"], "x");
        assert!(read_json(&dir.path().join("missing.json")).is_err());

        let entries = [
            DirEntryInfo {
                name: "package.json".into(),
                is_dir: false,
            },
            DirEntryInfo {
                name: "node_modules".into(),
                is_dir: true,
            },
        ];
        assert!(has_file(&entries, "package.json"));
        assert!(has_dir(&entries, "node_modules"));
        assert!(!has_dir(&entries, "package.json"));
    }
}
