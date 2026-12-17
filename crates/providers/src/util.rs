//! Helpers shared by providers.

use std::path::{Path, PathBuf};

use vixist_core::{Artifact, ArtifactKind, CleanCommand, DirEntryInfo, Error, ProjectHit, Result};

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

/// Lockfiles that identify a Node package manager, first match wins.
const NODE_LOCKFILES: &[(&str, &str)] = &[
    ("pnpm-lock.yaml", "pnpm"),
    ("yarn.lock", "yarn"),
    ("bun.lock", "bun"),
    ("bun.lockb", "bun"),
    ("package-lock.json", "npm"),
];

/// Provider id of the package manager owning a Node project, from its lockfile.
/// npm is the fallback, so exactly one provider claims each project.
pub fn node_manager(entries: &[DirEntryInfo]) -> &'static str {
    NODE_LOCKFILES
        .iter()
        .find(|(file, _)| has_file(entries, file))
        .map_or("npm", |&(_, id)| id)
}

/// Shared `detect_project` for npm, pnpm, yarn and bun: `node_modules` and
/// `.yarn/cache` of a `package.json` project, only when `id` owns the project.
pub fn node_project_hits(
    id: &str,
    dir: &Path,
    entries: &[DirEntryInfo],
) -> Option<Vec<ProjectHit>> {
    if !has_file(entries, "package.json") || node_manager(entries) != id {
        return None;
    }
    let mut hits = Vec::new();
    if has_dir(entries, "node_modules") {
        hits.push(ProjectHit {
            path: dir.join("node_modules"),
            name: "node_modules".into(),
            kind: ArtifactKind::Dependencies,
            version: None,
        });
    }
    // symlink_metadata: never treat a symlinked .yarn/cache as ours.
    let yarn_cache = dir.join(".yarn").join("cache");
    if has_dir(entries, ".yarn") && std::fs::symlink_metadata(&yarn_cache).is_ok_and(|m| m.is_dir())
    {
        hits.push(ProjectHit {
            path: yarn_cache,
            name: ".yarn/cache".into(),
            kind: ArtifactKind::Cache,
            version: None,
        });
    }
    (!hits.is_empty()).then_some(hits)
}

/// A Node tool command. On Windows npm, pnpm and yarn are usually `.cmd` shims, which
/// `Command::new` does not resolve without the extension; a standalone `pnpm.exe` wins.
pub fn node_cmd(program: &str, args: &[&str]) -> CleanCommand {
    let program = if cfg!(windows) && program != "bun" {
        let exe = format!("{program}.exe");
        let on_path = std::env::var_os("PATH")
            .is_some_and(|p| std::env::split_paths(&p).any(|d| d.join(&exe).is_file()));
        if on_path {
            exe
        } else {
            format!("{program}.cmd")
        }
    } else {
        program.to_string()
    };
    CleanCommand {
        program,
        args: args.iter().map(|a| a.to_string()).collect(),
    }
}

/// A sized `Scope::Cache` artifact for `path`, or `None` when it is not a real directory.
pub fn cache_artifact(provider: &str, name: &str, path: PathBuf) -> Option<Artifact> {
    if !std::fs::symlink_metadata(&path).is_ok_and(|m| m.is_dir()) {
        return None;
    }
    Some(Artifact {
        provider: provider.into(),
        name: name.into(),
        version: None,
        size: vixist_core::size::dir_size(&path).bytes,
        path,
        scope: vixist_core::Scope::Cache,
        kind: ArtifactKind::Cache,
        last_used: None,
        stale: false,
        safety: Default::default(),
        safety_reason: String::new(),
    })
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

    fn entries_of(dir: &Path) -> Vec<DirEntryInfo> {
        std::fs::read_dir(dir)
            .unwrap()
            .map(|e| {
                let e = e.unwrap();
                DirEntryInfo {
                    name: e.file_name().to_string_lossy().into_owned(),
                    is_dir: e.file_type().unwrap().is_dir(),
                }
            })
            .collect()
    }

    /// Fixture project with `files` and a node_modules dir; returns which ids claim it.
    fn claimants(files: &[&str]) -> (tempfile::TempDir, Vec<&'static str>) {
        let dir = tempfile::tempdir().unwrap();
        for f in files {
            std::fs::write(dir.path().join(f), "").unwrap();
        }
        std::fs::create_dir(dir.path().join("node_modules")).unwrap();
        let entries = entries_of(dir.path());
        let ids = ["npm", "pnpm", "yarn", "bun"]
            .into_iter()
            .filter(|id| node_project_hits(id, dir.path(), &entries).is_some())
            .collect();
        (dir, ids)
    }

    #[test]
    fn each_lockfile_has_exactly_one_owner() {
        let cases: &[(&[&str], &str)] = &[
            (&["package.json"], "npm"),
            (&["package.json", "package-lock.json"], "npm"),
            (&["package.json", "pnpm-lock.yaml"], "pnpm"),
            (&["package.json", "yarn.lock"], "yarn"),
            (&["package.json", "bun.lockb"], "bun"),
            (&["package.json", "bun.lock"], "bun"),
            (
                &["package.json", "package-lock.json", "pnpm-lock.yaml"],
                "pnpm",
            ),
        ];
        for (files, want) in cases {
            let (_dir, ids) = claimants(files);
            assert_eq!(ids, [*want], "{files:?}");
        }
        let (_dir, ids) = claimants(&["yarn.lock"]);
        assert!(ids.is_empty(), "no package.json, not a project");
    }

    #[test]
    fn node_hits_include_yarn_cache() {
        let dir = tempfile::tempdir().unwrap();
        std::fs::write(dir.path().join("package.json"), "{}").unwrap();
        std::fs::write(dir.path().join("yarn.lock"), "").unwrap();
        std::fs::create_dir_all(dir.path().join(".yarn/cache")).unwrap();
        let hits = node_project_hits("yarn", dir.path(), &entries_of(dir.path())).unwrap();
        assert_eq!(hits.len(), 1);
        assert_eq!(hits[0].path, dir.path().join(".yarn").join("cache"));
        assert_eq!(hits[0].kind, ArtifactKind::Cache);

        std::fs::create_dir(dir.path().join("node_modules")).unwrap();
        let hits = node_project_hits("yarn", dir.path(), &entries_of(dir.path())).unwrap();
        assert_eq!(hits[0].name, "node_modules");
        assert_eq!(hits[0].kind, ArtifactKind::Dependencies);
        assert_eq!(hits.len(), 2);

        // package.json without any artifact dir is not reported.
        let empty = tempfile::tempdir().unwrap();
        std::fs::write(empty.path().join("package.json"), "{}").unwrap();
        assert!(node_project_hits("npm", empty.path(), &entries_of(empty.path())).is_none());
    }
}
