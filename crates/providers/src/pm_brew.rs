//! Homebrew `PackageManager` (#44) for formulae and casks: `brew install [--cask]`,
//! `brew uninstall [--cask] [--zap]`, `brew upgrade`, `brew outdated --json=v2`,
//! formulae.brew.sh search. Refuses to run as root. macOS only.

use std::collections::HashSet;
use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime};

use serde::{Deserialize, Serialize};
use vixist_core::{
    CleanCommand, Error, InstalledPackage, OpKind, Outdated, PackageManager, PackageRef, Provider,
    Result, Scope, SearchHit,
};

use crate::pm_npm::run_capture;
use crate::util::{env_path, read_json, subdirs};

const READ_TIMEOUT: Duration = Duration::from_secs(120);
const HTTP_TIMEOUT: Duration = Duration::from_secs(60);
const INDEX_MAX_AGE: Duration = Duration::from_secs(24 * 60 * 60);
const API: &str = "https://formulae.brew.sh/api";

pub struct BrewManager;

impl PackageManager for BrewManager {
    fn id(&self) -> &'static str {
        "brew"
    }

    fn display_name(&self) -> &'static str {
        "Homebrew"
    }

    fn available(&self) -> bool {
        prefix().is_some()
    }

    fn supports(&self, _op: OpKind) -> bool {
        true // Purge only for casks: rows carry `cask`, and `command` refuses formulae.
    }

    fn command(&self, op: OpKind, pkg: &PackageRef) -> Result<CleanCommand> {
        self.validate(pkg)?;
        refuse_root(is_root())?;
        let prefix = prefix().ok_or_else(|| err("Homebrew is not installed"))?;
        if matches!(op, OpKind::Uninstall | OpKind::Purge) {
            if let Some(why) = protected_in(&prefix, pkg) {
                return Err(Error::Refused(why));
            }
        }
        build(&prefix, op, pkg)
    }

    fn list_installed(&self) -> Result<Vec<InstalledPackage>> {
        Ok(crate::homebrew::Homebrew
            .list_global()?
            .into_iter()
            .filter(|a| a.scope == Scope::Global)
            .map(|a| InstalledPackage {
                manager: "brew".into(),
                cask: a.path.parent().is_some_and(|d| d.ends_with("Caskroom")),
                name: a.name,
                version: a.version,
                latest: None,
                size: a.size,
                path: Some(a.path),
            })
            .collect())
    }

    fn outdated(&self) -> Result<Vec<Outdated>> {
        refuse_root(is_root())?;
        let prefix = prefix().ok_or_else(|| err("Homebrew is not installed"))?;
        let cmd = brew(&prefix, &["outdated", "--json=v2"]);
        let env = [
            ("HOMEBREW_NO_AUTO_UPDATE", "1"),
            ("HOMEBREW_NO_ENV_HINTS", "1"),
        ];
        let out = run_capture(&cmd, &env, READ_TIMEOUT)?;
        parse_outdated(&out.stdout).map_err(|_| err(out.failure("brew")))
    }

    fn search(&self, query: &str) -> Result<Vec<SearchHit>> {
        let path = dirs::cache_dir()
            .ok_or_else(|| err("no cache directory"))?
            .join("vixist")
            .join("brew-search-index.json");
        Ok(search_index(&load_index(&path)?, query))
    }

    fn protected(&self, pkg: &PackageRef) -> Option<String> {
        prefix()
            .and_then(|p| protected_in(&p, pkg))
            .or_else(|| vixist_core::validate::protected(pkg))
    }
}

/// Command for `op` on an already validated `pkg`. Casks are detected from the Caskroom when
/// the caller did not set `cask`, because installed listings do not carry it.
fn build(prefix: &Path, op: OpKind, pkg: &PackageRef) -> Result<CleanCommand> {
    if pkg.version.is_some() {
        return Err(Error::Refused(
            "Homebrew installs only the latest version; use a versioned formula such as python@3.12"
                .into(),
        ));
    }
    let installed_cask = || {
        !prefix.join("Cellar").join(short_name(&pkg.name)).exists()
            && prefix.join("Caskroom").join(short_name(&pkg.name)).is_dir()
    };
    let cask = pkg.cask || (op != OpKind::Install && installed_cask());
    let mut args: Vec<&str> = match op {
        OpKind::Install => vec!["install"],
        OpKind::Uninstall => vec!["uninstall"],
        OpKind::Upgrade => vec!["upgrade"],
        OpKind::Purge if cask => vec!["uninstall", "--zap"],
        OpKind::Purge => {
            return Err(Error::Refused(
                "purge (--zap) is only available for casks".into(),
            ))
        }
    };
    args.push(if cask { "--cask" } else { "--formula" });
    args.push(&pkg.name);
    Ok(brew(prefix, &args))
}

/// Absolute brew path: an app started from Finder has no Homebrew dir on PATH.
fn brew(prefix: &Path, args: &[&str]) -> CleanCommand {
    CleanCommand {
        program: prefix
            .join("bin")
            .join("brew")
            .to_string_lossy()
            .into_owned(),
        args: args.iter().map(|a| a.to_string()).collect(),
    }
}

/// HOMEBREW_PREFIX, else `/opt/homebrew` or `/usr/local`, when it has `bin/brew`.
fn prefix() -> Option<PathBuf> {
    env_path(&["HOMEBREW_PREFIX"], || {
        ["/opt/homebrew", "/usr/local"]
            .iter()
            .map(PathBuf::from)
            .find(|p| p.join("bin").join("brew").is_file())
    })
    .filter(|p| p.join("bin").join("brew").is_file())
}

fn is_root() -> bool {
    rustix::process::geteuid().is_root()
}

/// Homebrew itself refuses root; fail early with a clear message instead.
fn refuse_root(root: bool) -> Result<()> {
    if root {
        return Err(Error::Refused(
            "Homebrew must not run as root; start Vixist as your normal user".into(),
        ));
    }
    Ok(())
}

/// brew itself, or a formula another installed formula depends on. A tap-qualified name
/// (`homebrew/core/openssl@3`) is checked by its formula name, which is what the Cellar uses.
fn protected_in(prefix: &Path, pkg: &PackageRef) -> Option<String> {
    let name = short_name(&pkg.name);
    if name == "brew" || name == "homebrew" {
        return Some("Homebrew cannot uninstall itself".into());
    }
    if pkg.cask {
        return None;
    }
    let users = dependents(&prefix.join("Cellar"), name);
    (!users.is_empty()).then(|| {
        format!(
            "{} is needed by installed formulae: {}",
            pkg.name,
            users.join(", ")
        )
    })
}

/// Formula name without its tap: `user/tap/name` -> `name`.
fn short_name(name: &str) -> &str {
    name.rsplit('/').next().unwrap_or(name)
}

/// Installed formulae whose install receipts list `name` as a runtime dependency.
fn dependents(cellar: &Path, name: &str) -> Vec<String> {
    subdirs(cellar)
        .into_iter()
        .filter(|(f, _)| f != name)
        .filter(|(_, dir)| {
            subdirs(dir).into_iter().any(|(_, ver)| {
                read_json(&ver.join("INSTALL_RECEIPT.json")).is_ok_and(|r| {
                    r["runtime_dependencies"]
                        .as_array()
                        .into_iter()
                        .flatten()
                        .filter_map(|d| d["full_name"].as_str())
                        // Tap formulae are `user/tap/name`.
                        .any(|d| d == name || d.rsplit('/').next() == Some(name))
                })
            })
        })
        .map(|(f, _)| f)
        .collect()
}

/// `brew outdated --json=v2`: `{"formulae": [...], "casks": [...]}` with
/// `name`, `installed_versions` and `current_version`.
fn parse_outdated(stdout: &str) -> Result<Vec<Outdated>> {
    // brew may print warnings before the JSON on stdout.
    let json = stdout.find('{').map_or(stdout, |i| &stdout[i..]);
    let v: serde_json::Value = serde_json::from_str(json)?;
    let entries = ["formulae", "casks"]
        .iter()
        .flat_map(|k| v[k].as_array().cloned().unwrap_or_default());
    Ok(entries
        .filter_map(|e| {
            Some(Outdated {
                // Tap formulae come as `user/tap/name`; installed rows use the Cellar name.
                name: short_name(e["name"].as_str()?).to_string(),
                current: e["installed_versions"].as_array()?.last()?.as_str()?.into(),
                latest: e["current_version"].as_str()?.to_string(),
            })
        })
        .collect())
}

/// Compact search index kept on disk instead of the ~50 MB API files.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
struct IndexEntry {
    name: String,
    version: Option<String>,
    desc: Option<String>,
    cask: bool,
}

/// Index at `path`, downloaded again when missing, unreadable or older than 24h.
fn load_index(path: &Path) -> Result<Vec<IndexEntry>> {
    let fresh = std::fs::metadata(path)
        .and_then(|m| m.modified())
        .is_ok_and(|t| SystemTime::now().duration_since(t).unwrap_or_default() < INDEX_MAX_AGE);
    if fresh {
        if let Ok(idx) = read_json(path).and_then(|v| Ok(serde_json::from_value(v)?)) {
            return Ok(idx);
        }
    }
    let mut idx = index_from(&fetch("formula.json")?, false);
    idx.extend(index_from(&fetch("cask.json")?, true));
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir)?;
    }
    std::fs::write(path, serde_json::to_vec(&idx)?)?;
    Ok(idx)
}

fn fetch(file: &str) -> Result<serde_json::Value> {
    let body = ureq::Agent::config_builder()
        .timeout_global(Some(HTTP_TIMEOUT))
        .build()
        .new_agent()
        .get(format!("{API}/{file}"))
        .call()
        .and_then(|mut r| r.body_mut().with_config().limit(200 << 20).read_to_vec())
        .map_err(|e| err(format!("formulae.brew.sh {file}: {e}")))?;
    Ok(serde_json::from_slice(&body)?)
}

/// Entries from `formula.json` (`name`, `desc`, `versions.stable`) or `cask.json`
/// (`token`, `desc`, `version`).
fn index_from(api: &serde_json::Value, cask: bool) -> Vec<IndexEntry> {
    let s = |v: &serde_json::Value| v.as_str().map(String::from);
    api.as_array()
        .into_iter()
        .flatten()
        .filter_map(|e| {
            Some(IndexEntry {
                name: s(&e[if cask { "token" } else { "name" }])?,
                version: s(if cask {
                    &e["version"]
                } else {
                    &e["versions"]["stable"]
                }),
                desc: s(&e["desc"]),
                cask,
            })
        })
        .collect()
}

/// Up to 20 hits: exact name, then name contains `query`, then description contains it.
/// Casks set [`SearchHit::cask`] and are also marked in the description.
fn search_index(idx: &[IndexEntry], query: &str) -> Vec<SearchHit> {
    let q = query.trim().to_lowercase();
    if q.is_empty() {
        return Vec::new();
    }
    let rank = |e: &IndexEntry| {
        let name = e.name.to_lowercase();
        if name == q {
            Some(0)
        } else if name.contains(&q) {
            Some(1)
        } else {
            let d = e.desc.as_deref().unwrap_or_default().to_lowercase();
            d.contains(&q).then_some(2)
        }
    };
    let mut hits: Vec<_> = idx.iter().filter_map(|e| Some((rank(e)?, e))).collect();
    hits.sort_by_key(|(r, e)| (*r, e.cask, e.name.len()));
    let mut seen = HashSet::new();
    hits.into_iter()
        .filter(|(_, e)| seen.insert((e.name.clone(), e.cask)))
        .take(20)
        .map(|(_, e)| SearchHit {
            name: e.name.clone(),
            version: e.version.clone(),
            description: match (&e.desc, e.cask) {
                (Some(d), true) => Some(format!("{d} (cask)")),
                (None, true) => Some("(cask)".into()),
                (d, false) => d.clone(),
            },
            cask: e.cask,
        })
        .collect()
}

fn err(message: impl Into<String>) -> Error {
    Error::Provider {
        provider: "brew".into(),
        message: message.into(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn pkg(name: &str, cask: bool) -> PackageRef {
        PackageRef {
            manager: "brew".into(),
            name: name.into(),
            version: None,
            cask,
        }
    }

    fn line(prefix: &Path, op: OpKind, p: &PackageRef) -> Result<String> {
        build(prefix, op, p).map(|c| c.args.join(" "))
    }

    fn fixture_prefix() -> tempfile::TempDir {
        let tmp = tempfile::tempdir().unwrap();
        let p = tmp.path();
        for d in [
            "Cellar/gmp/6.3.0",
            "Cellar/shellcheck/0.12.0",
            "Cellar/actionlint/1.7.12",
            "Caskroom/drawio/24.0",
        ] {
            std::fs::create_dir_all(p.join(d)).unwrap();
        }
        std::fs::write(
            p.join("Cellar/actionlint/1.7.12/INSTALL_RECEIPT.json"),
            r#"{"runtime_dependencies": [{"full_name": "gmp"},
                {"full_name": "koekeishiya/formulae/shellcheck"}]}"#,
        )
        .unwrap();
        tmp
    }

    #[test]
    fn builds_commands() {
        let tmp = fixture_prefix();
        let p = tmp.path();
        let f = pkg("hello", false);
        assert_eq!(
            line(p, OpKind::Install, &f).unwrap(),
            "install --formula hello"
        );
        assert_eq!(
            line(p, OpKind::Upgrade, &f).unwrap(),
            "upgrade --formula hello"
        );
        assert_eq!(
            line(p, OpKind::Uninstall, &f).unwrap(),
            "uninstall --formula hello"
        );
        assert!(line(p, OpKind::Purge, &f).is_err());
        let c = pkg("firefox", true);
        assert_eq!(
            line(p, OpKind::Install, &c).unwrap(),
            "install --cask firefox"
        );
        assert_eq!(
            line(p, OpKind::Purge, &c).unwrap(),
            "uninstall --zap --cask firefox"
        );
        // An installed cask is found in the Caskroom without the flag.
        let d = pkg("drawio", false);
        assert_eq!(
            line(p, OpKind::Purge, &d).unwrap(),
            "uninstall --zap --cask drawio"
        );
        let versioned = PackageRef {
            version: Some("1.0".into()),
            ..f
        };
        assert!(line(p, OpKind::Install, &versioned).is_err());
        let prog = build(p, OpKind::Install, &pkg("hello", false))
            .unwrap()
            .program;
        assert_eq!(PathBuf::from(prog), p.join("bin/brew"));
    }

    #[test]
    fn rejects_bad_names_and_root() {
        for n in ["--force", "a;rm -rf /", "a b", "$(x)"] {
            assert!(
                BrewManager
                    .command(OpKind::Install, &pkg(n, false))
                    .is_err(),
                "{n}"
            );
        }
        assert!(matches!(refuse_root(true), Err(Error::Refused(_))));
        assert!(refuse_root(false).is_ok());
    }

    #[test]
    fn protects_brew_and_dependencies() {
        let tmp = fixture_prefix();
        let p = tmp.path();
        let why = protected_in(p, &pkg("gmp", false)).unwrap();
        assert!(why.contains("actionlint"), "{why}");
        assert!(protected_in(p, &pkg("shellcheck", false)).is_some());
        assert!(protected_in(p, &pkg("actionlint", false)).is_none());
        assert!(protected_in(p, &pkg("brew", false)).is_some());
        assert!(protected_in(p, &pkg("drawio", true)).is_none());
        // The tap prefix must not hide brew itself or a needed formula.
        assert!(protected_in(p, &pkg("homebrew/core/gmp", false)).is_some());
        assert!(protected_in(p, &pkg("homebrew/core/brew", false)).is_some());
        assert!(BrewManager
            .command(OpKind::Uninstall, &pkg("homebrew/brew/brew", false))
            .is_err());
    }

    #[test]
    fn parses_outdated_fixture() {
        let out = r#"Warning: something deprecated
{
  "formulae": [{"name": "awscli", "installed_versions": ["2.35.24"],
                "current_version": "2.44.2", "pinned": false, "pinned_version": null}],
  "casks": [{"name": "azure-cli", "installed_versions": ["2.91.0"],
             "current_version": "2.94.1"},
            {"name": "aws/tap/eksctl", "installed_versions": ["0.1"],
             "current_version": "0.2"}]
}"#;
        let got = parse_outdated(out).unwrap();
        assert_eq!(got.len(), 3);
        assert_eq!(got[2].name, "eksctl");
        assert_eq!(
            (
                got[0].name.as_str(),
                got[0].current.as_str(),
                got[0].latest.as_str()
            ),
            ("awscli", "2.35.24", "2.44.2")
        );
        assert_eq!(got[1].name, "azure-cli");
        assert!(parse_outdated("Error: no such command").is_err());
    }

    #[test]
    fn builds_and_searches_index() {
        let formulae = serde_json::json!([
            {"name": "hello", "desc": "Program providing model for GNU coding standards",
             "versions": {"stable": "2.12.2"}},
            {"name": "othello", "desc": "Board game", "versions": {"stable": "1.0"}},
            {"name": "jq", "desc": "Say hello to JSON", "versions": {}},
        ]);
        let casks = serde_json::json!([
            {"token": "hello", "desc": null, "version": "3.0"},
            {"name": ["broken"]},
        ]);
        let mut idx = index_from(&formulae, false);
        idx.extend(index_from(&casks, true));
        assert_eq!(idx.len(), 4);
        let hits = search_index(&idx, "Hello");
        let names: Vec<_> = hits.iter().map(|h| h.name.as_str()).collect();
        assert_eq!(names, ["hello", "hello", "othello", "jq"]);
        assert_eq!(hits[0].version.as_deref(), Some("2.12.2"));
        assert_eq!(hits[1].description.as_deref(), Some("(cask)"));
        assert!(hits[1].cask && !hits[0].cask);
        assert!(search_index(&idx, "  ").is_empty());
    }

    #[test]
    fn fresh_index_is_read_from_disk() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("idx.json");
        let idx = vec![IndexEntry {
            name: "hello".into(),
            version: None,
            desc: None,
            cask: false,
        }];
        std::fs::write(&path, serde_json::to_vec(&idx).unwrap()).unwrap();
        assert_eq!(load_index(&path).unwrap(), idx);
    }

    /// Real install + uninstall of the `hello` formula. Run with
    /// `cargo test -- --ignored brew_smoke`.
    #[test]
    #[ignore = "installs a real Homebrew formula"]
    fn brew_smoke() {
        let p = pkg("hello", false);
        let run = |op| {
            let cmd = BrewManager.command(op, &p).unwrap();
            let env = [("HOMEBREW_NO_AUTO_UPDATE", "1")];
            let out = run_capture(&cmd, &env, Duration::from_secs(600)).unwrap();
            assert_eq!(out.code, Some(0), "{}", out.stderr);
        };
        let listed = || {
            BrewManager
                .list_installed()
                .unwrap()
                .iter()
                .any(|i| i.name == "hello")
        };
        assert!(!listed(), "hello was already installed; not touching it");
        run(OpKind::Install);
        assert!(listed());
        run(OpKind::Uninstall);
        assert!(!listed());
        assert!(BrewManager
            .search("hello")
            .unwrap()
            .iter()
            .any(|h| h.name == "hello"));
        BrewManager.outdated().unwrap();
    }
}
