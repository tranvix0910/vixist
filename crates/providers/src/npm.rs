//! Node.js (npm): node_modules, global packages, ~/.npm cache.

use std::ffi::OsStr;
use std::path::{Path, PathBuf};

use vixist_core::size::dir_size;
use vixist_core::{
    Artifact, ArtifactKind, CleanCommand, DirEntryInfo, ProjectHit, Provider, Result, Scope,
};

use crate::util;

pub struct Npm;

impl Provider for Npm {
    fn id(&self) -> &'static str {
        "npm"
    }

    fn display_name(&self) -> &'static str {
        "npm"
    }

    fn global_locations(&self) -> Vec<PathBuf> {
        global_roots()
            .into_iter()
            // The cache root, not just _cacache: `_npx` holds node_modules trees too.
            .chain(cache_dir().and_then(|c| c.parent().map(Path::to_path_buf)))
            .collect()
    }

    fn detect_project(&self, dir: &Path, entries: &[DirEntryInfo]) -> Option<Vec<ProjectHit>> {
        util::node_project_hits(self.id(), dir, entries)
    }

    fn list_global(&self) -> Result<Vec<Artifact>> {
        let mut out: Vec<Artifact> = global_roots()
            .iter()
            .flat_map(|r| global_packages(r))
            .collect();
        if let Some(cache) = cache_dir().filter(|c| c.is_dir()) {
            out.push(artifact(
                "npm cache".into(),
                None,
                cache,
                Scope::Cache,
                ArtifactKind::Cache,
            ));
        }
        for a in &mut out {
            a.size = dir_size(&a.path).bytes;
        }
        Ok(out)
    }

    fn native_clean_command(&self, artifact: &Artifact) -> Option<CleanCommand> {
        (artifact.scope == Scope::Cache)
            .then(|| util::node_cmd("npm", &["cache", "clean", "--force"]))
    }
}

fn artifact(
    name: String,
    version: Option<String>,
    path: PathBuf,
    scope: Scope,
    kind: ArtifactKind,
) -> Artifact {
    Artifact {
        provider: "npm".into(),
        name,
        version,
        path,
        scope,
        kind,
        size: 0,
        last_used: None,
        stale: false,
        safety: Default::default(),
        safety_reason: String::new(),
    }
}

/// Value of `key` in an `.npmrc` file, with a leading `~` expanded.
fn npmrc_value(npmrc: &Path, key: &str) -> Option<PathBuf> {
    let text = std::fs::read_to_string(npmrc).ok()?;
    let value = text.lines().find_map(|line| {
        let (k, v) = line.split_once('=')?;
        (k.trim().eq_ignore_ascii_case(key)).then(|| v.trim().trim_matches('"').to_string())
    })?;
    match value.strip_prefix("~/").or(value.strip_prefix("~\\")) {
        Some(rest) => util::home_join(rest),
        None => (!value.is_empty()).then(|| PathBuf::from(value)),
    }
}

fn user_npmrc() -> Option<PathBuf> {
    util::env_path(&["NPM_CONFIG_USERCONFIG", "npm_config_userconfig"], || {
        util::home_join(".npmrc")
    })
}

/// Global `node_modules` folders. The first one belongs to the npm in use. A prefix set by env
/// or `~/.npmrc` is the only one; otherwise the usual folders of other Node installs follow.
pub(crate) fn global_roots() -> Vec<PathBuf> {
    let configured = util::env_path(&["NPM_CONFIG_PREFIX", "npm_config_prefix"], || {
        user_npmrc().and_then(|rc| npmrc_value(&rc, "prefix"))
    });
    if let Some(prefix) = configured {
        return vec![global_root(&prefix)];
    }
    let mut roots: Vec<PathBuf> = Vec::new();
    let active = std::env::var_os("PATH").and_then(|p| active_prefix(&p));
    for root in active
        .into_iter()
        .chain(default_prefixes())
        .map(|p| global_root(&p))
    {
        if !roots.contains(&root) {
            roots.push(root);
        }
    }
    roots
}

/// npm's installer on Windows always sets this prefix, whichever Node runs it.
#[cfg(windows)]
fn default_prefixes() -> Vec<PathBuf> {
    util::env_path(&["APPDATA"], dirs::data_dir)
        .map(|d| d.join("npm"))
        .into_iter()
        .collect()
}

#[cfg(windows)]
fn active_prefix(_path: &OsStr) -> Option<PathBuf> {
    None
}

#[cfg(not(windows))]
fn default_prefixes() -> Vec<PathBuf> {
    // Homebrew on Apple silicon, then the node installer / Intel Homebrew default.
    ["/opt/homebrew", "/usr/local"]
        .into_iter()
        .map(PathBuf::from)
        .chain(util::home_join(".npm-global"))
        .filter(|p| global_root(p).is_dir())
        .collect()
}

/// Prefix of the npm found on `path`, as npm works it out: the `prefix` in its built-in npmrc
/// (Homebrew sets one), else the folder above the real `node` binary (nvm, fnm, installers).
#[cfg(not(windows))]
fn active_prefix(path: &OsStr) -> Option<PathBuf> {
    let real = |program: &str| {
        std::env::split_paths(path)
            .map(|d| d.join(program))
            .find(|f| f.is_file())
            .and_then(|f| f.canonicalize().ok())
    };
    // <npm package>/bin/npm-cli.js
    let builtin = real("npm")
        .and_then(|cli| npmrc_value(&cli.parent()?.parent()?.join("npmrc"), "prefix"))
        .filter(|p| p.is_absolute());
    builtin
        .or_else(|| Some(real("node")?.parent()?.parent()?.to_path_buf()))
        .filter(|p| global_root(p).is_dir())
}

/// `node_modules` dir holding global packages for `prefix`.
fn global_root(prefix: &Path) -> PathBuf {
    if cfg!(windows) {
        prefix.join("node_modules")
    } else {
        prefix.join("lib").join("node_modules")
    }
}

/// npm content cache: `<cache>/_cacache`.
fn cache_dir() -> Option<PathBuf> {
    util::env_path(&["NPM_CONFIG_CACHE", "npm_config_cache"], || {
        user_npmrc()
            .and_then(|rc| npmrc_value(&rc, "cache"))
            .or_else(default_cache)
    })
    .map(|c| c.join("_cacache"))
}

#[cfg(windows)]
fn default_cache() -> Option<PathBuf> {
    util::env_path(&["LOCALAPPDATA"], dirs::data_local_dir).map(|d| d.join("npm-cache"))
}

#[cfg(not(windows))]
fn default_cache() -> Option<PathBuf> {
    util::home_join(".npm")
}

/// Packages directly under a global `node_modules`, including `@scope/name`.
/// Symlinked packages (`npm link`) are skipped: their files live elsewhere.
fn global_packages(root: &Path) -> Vec<Artifact> {
    let mut out = Vec::new();
    for (name, path) in real_subdirs(root) {
        if name.starts_with('.') {
            continue;
        }
        if name.starts_with('@') {
            for (sub, sub_path) in real_subdirs(&path) {
                out.extend(package(&sub_path, &format!("{name}/{sub}")));
            }
        } else {
            out.extend(package(&path, &name));
        }
    }
    out.sort_by(|a, b| a.name.cmp(&b.name));
    out
}

fn real_subdirs(dir: &Path) -> Vec<(String, PathBuf)> {
    let Ok(rd) = std::fs::read_dir(dir) else {
        return Vec::new();
    };
    rd.flatten()
        .filter(|e| e.file_type().is_ok_and(|t| t.is_dir()))
        .map(|e| (e.file_name().to_string_lossy().into_owned(), e.path()))
        .collect()
}

fn package(dir: &Path, dir_name: &str) -> Option<Artifact> {
    let json = util::read_json(&dir.join("package.json")).ok()?;
    let name = json["name"].as_str().unwrap_or(dir_name).to_string();
    let version = json["version"].as_str().map(String::from);
    Some(artifact(
        name,
        version,
        dir.to_path_buf(),
        Scope::Global,
        ArtifactKind::Package,
    ))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn write_pkg(dir: &Path, json: &str) {
        std::fs::create_dir_all(dir).unwrap();
        std::fs::write(dir.join("package.json"), json).unwrap();
    }

    #[test]
    fn lists_plain_and_scoped_packages() {
        let root = tempfile::tempdir().unwrap();
        let r = root.path();
        write_pkg(&r.join("npm"), r#"{"name":"npm","version":"11.0.0"}"#);
        write_pkg(
            &r.join("@aws/agentcore"),
            r#"{"name":"@aws/agentcore","version":"0.24.1"}"#,
        );
        write_pkg(&r.join(".hidden"), r#"{"name":"x"}"#);
        std::fs::create_dir(r.join("no-manifest")).unwrap();

        let pkgs = global_packages(r);
        let got: Vec<_> = pkgs
            .iter()
            .map(|a| (a.name.as_str(), a.version.as_deref()))
            .collect();
        assert_eq!(
            got,
            [("@aws/agentcore", Some("0.24.1")), ("npm", Some("11.0.0"))]
        );
        assert_eq!(pkgs[0].path, r.join("@aws").join("agentcore"));
        assert_eq!(pkgs[0].scope, Scope::Global);
        assert!(global_packages(&r.join("missing")).is_empty());
    }

    #[test]
    fn reads_npmrc_values() {
        let dir = tempfile::tempdir().unwrap();
        let rc = dir.path().join(".npmrc");
        std::fs::write(
            &rc,
            "; comment\nregistry=https://x\nprefix = /opt/npm\ncache=~/c\n",
        )
        .unwrap();
        assert_eq!(npmrc_value(&rc, "prefix"), Some(PathBuf::from("/opt/npm")));
        assert_eq!(npmrc_value(&rc, "cache"), util::home_join("c"));
        assert_eq!(npmrc_value(&rc, "missing"), None);
    }

    /// nvm and fnm keep each Node in its own folder; fnm puts a symlink to it on PATH.
    #[cfg(unix)]
    #[test]
    fn active_prefix_follows_node_on_path() {
        let dir = tempfile::tempdir().unwrap();
        let base = dir.path().canonicalize().unwrap();
        let node = base.join("versions/node/v22.1.0");
        std::fs::create_dir_all(node.join("bin")).unwrap();
        std::fs::write(node.join("bin/node"), "").unwrap();
        let shell = base.join("shell");
        std::os::unix::fs::symlink(&node, &shell).unwrap();
        let path = std::env::join_paths([base.join("empty"), shell.join("bin")]).unwrap();

        assert_eq!(active_prefix(&path), None, "no global node_modules yet");
        write_pkg(&global_root(&node).join("npm"), r#"{"name":"npm"}"#);
        assert_eq!(active_prefix(&path), Some(node));
        assert_eq!(active_prefix(OsStr::new("")), None);
    }

    /// Homebrew links bin/node into the Cellar and sets the real prefix in npm's own npmrc.
    #[cfg(unix)]
    #[test]
    fn active_prefix_reads_builtin_npmrc() {
        let dir = tempfile::tempdir().unwrap();
        let brew = dir.path().canonicalize().unwrap();
        let cellar = brew.join("Cellar/node/24.1.0/bin");
        let npm = global_root(&brew).join("npm");
        for d in [&cellar, &npm.join("bin"), &brew.join("bin")] {
            std::fs::create_dir_all(d).unwrap();
        }
        std::fs::write(cellar.join("node"), "").unwrap();
        std::fs::write(npm.join("bin/npm-cli.js"), "").unwrap();
        std::fs::write(npm.join("npmrc"), format!("prefix = {}\n", brew.display())).unwrap();
        let link = std::os::unix::fs::symlink::<PathBuf, PathBuf>;
        link(cellar.join("node"), brew.join("bin/node")).unwrap();
        link(npm.join("bin/npm-cli.js"), brew.join("bin/npm")).unwrap();

        assert_eq!(active_prefix(brew.join("bin").as_os_str()), Some(brew));
    }

    #[test]
    fn env_overrides_and_clean_command() {
        let dir = tempfile::tempdir().unwrap();
        let prefix = dir.path().join("prefix");
        write_pkg(
            &global_root(&prefix).join("left-pad"),
            r#"{"name":"left-pad","version":"1.3.0"}"#,
        );
        let cache = dir.path().join("cache");
        std::fs::create_dir_all(cache.join("_cacache")).unwrap();
        // Only this test reads these variables.
        std::env::set_var("NPM_CONFIG_PREFIX", &prefix);
        std::env::set_var("NPM_CONFIG_CACHE", &cache);

        let all = Npm.list_global().unwrap();
        assert_eq!(all.len(), 2);
        assert_eq!(all[0].name, "left-pad");
        assert_eq!(all[1].path, cache.join("_cacache"));
        assert_eq!(all[1].scope, Scope::Cache);

        let cmd = Npm.native_clean_command(&all[1]).unwrap();
        assert_eq!(cmd.args, ["cache", "clean", "--force"]);
        assert!(Npm.native_clean_command(&all[0]).is_none());
    }
}
