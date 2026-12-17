//! pnpm, yarn classic, bun, cargo, uv tool and pipx `PackageManager`s (#47).
//! Managers that are not installed report `available() == false`.
//!
//! Commands are built as argument lists and run by the job runner without a shell.
//! Searches go to the npm registry (pnpm, yarn, bun) and crates.io (cargo).

use std::io::Read;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

use serde_json::Value;
use vixist_core::{
    CleanCommand, Error, InstalledPackage, OpKind, Outdated, PackageManager, PackageRef, Result,
    SearchHit,
};

use crate::util;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    Pnpm,
    Yarn,
    Bun,
    Cargo,
    Uv,
    Pipx,
}

/// One of the managers in this module, picked by [`Kind`].
pub struct Manager(pub Kind);

const LIST_TIMEOUT: Duration = Duration::from_secs(60);
const HTTP_TIMEOUT: Duration = Duration::from_secs(15);
const USER_AGENT: &str = "vixist (https://github.com/tranvix0910/vixist)";
const SEARCH_LIMIT: &str = "20";

impl Manager {
    /// Executable name without a Windows extension.
    fn bin(&self) -> &'static str {
        match self.0 {
            Kind::Pnpm => "pnpm",
            Kind::Yarn => "yarn",
            Kind::Bun => "bun",
            Kind::Cargo => "cargo",
            Kind::Uv => "uv",
            Kind::Pipx => "pipx",
        }
    }

    fn cmd(&self, args: &[&str]) -> CleanCommand {
        match self.0 {
            // .cmd shims on Windows
            Kind::Pnpm | Kind::Yarn | Kind::Bun => util::node_cmd(self.bin(), args),
            _ => CleanCommand {
                program: self.bin().into(),
                args: args.iter().map(|a| a.to_string()).collect(),
            },
        }
    }

    fn pkg(
        &self,
        name: String,
        version: Option<String>,
        path: Option<PathBuf>,
    ) -> InstalledPackage {
        InstalledPackage {
            cask: false,
            manager: self.id().into(),
            name,
            version,
            latest: None,
            size: 0,
            path,
        }
    }
}

impl PackageManager for Manager {
    fn id(&self) -> &'static str {
        self.bin()
    }

    fn display_name(&self) -> &'static str {
        match self.0 {
            Kind::Pnpm => "pnpm",
            Kind::Yarn => "Yarn",
            Kind::Bun => "Bun",
            Kind::Cargo => "Cargo",
            Kind::Uv => "uv tool",
            Kind::Pipx => "pipx",
        }
    }

    fn available(&self) -> bool {
        on_path(self.bin())
    }

    fn supports(&self, op: OpKind) -> bool {
        match op {
            OpKind::Install | OpKind::Uninstall => true,
            OpKind::Upgrade => self.0 != Kind::Bun,
            OpKind::Purge => false,
        }
    }

    fn command(&self, op: OpKind, pkg: &PackageRef) -> Result<CleanCommand> {
        self.validate(pkg)?;
        if pkg.manager != self.id() {
            return Err(Error::Refused(format!(
                "{} is not a {} package",
                pkg.name,
                self.id()
            )));
        }
        if !self.supports(op) {
            return Err(Error::Refused(format!(
                "{} cannot {op:?} packages",
                self.display_name()
            )));
        }
        if matches!(op, OpKind::Uninstall | OpKind::Purge) {
            if let Some(why) = self.protected(pkg) {
                return Err(Error::Refused(why));
            }
        }
        let name = pkg.name.as_str();
        // Only an install pins a version.
        let version = pkg.version.as_deref().filter(|_| op == OpKind::Install);
        let npm_spec = version.map_or(name.to_string(), |v| format!("{name}@{v}"));
        let py_spec = version.map_or(name.to_string(), |v| format!("{name}=={v}"));
        let cmd = match (self.0, op) {
            (Kind::Pnpm, OpKind::Install) => self.cmd(&["add", "-g", &npm_spec]),
            (Kind::Pnpm, OpKind::Uninstall) => self.cmd(&["remove", "-g", name]),
            // --latest: the saved `^x.y.z` range would otherwise block a major upgrade.
            (Kind::Pnpm, _) => self.cmd(&["update", "-g", "--latest", name]),
            (Kind::Yarn, OpKind::Install) => self.cmd(&["global", "add", &npm_spec]),
            (Kind::Yarn, OpKind::Uninstall) => self.cmd(&["global", "remove", name]),
            (Kind::Yarn, _) => self.cmd(&["global", "upgrade", name, "--latest"]),
            (Kind::Bun, OpKind::Install) => self.cmd(&["add", "-g", &npm_spec]),
            (Kind::Bun, _) => self.cmd(&["remove", "-g", name]),
            (Kind::Cargo, OpKind::Uninstall) => self.cmd(&["uninstall", name]),
            // `cargo install` replaces an older installed version, so it is also the upgrade.
            (Kind::Cargo, _) => match version {
                Some(v) => self.cmd(&["install", name, "--version", v]),
                None => self.cmd(&["install", name]),
            },
            (Kind::Uv, OpKind::Install) => self.cmd(&["tool", "install", &py_spec]),
            (Kind::Uv, OpKind::Uninstall) => self.cmd(&["tool", "uninstall", name]),
            (Kind::Uv, _) => self.cmd(&["tool", "upgrade", name]),
            (Kind::Pipx, OpKind::Install) => self.cmd(&["install", &py_spec]),
            (Kind::Pipx, OpKind::Uninstall) => self.cmd(&["uninstall", name]),
            (Kind::Pipx, _) => self.cmd(&["upgrade", name]),
        };
        Ok(cmd)
    }

    fn list_installed(&self) -> Result<Vec<InstalledPackage>> {
        let rows = match self.0 {
            Kind::Bun => {
                let dir = bun_global_dir();
                return Ok(dir.map(|d| parse_bun(self, &d)).unwrap_or_default());
            }
            Kind::Cargo => {
                let file = util::env_path(&["CARGO_HOME"], || util::home_join(".cargo"))
                    .map(|h| h.join(".crates2.json"));
                if let Some(Ok(doc)) = file.filter(|f| f.is_file()).map(|f| util::read_json(&f)) {
                    return Ok(parse_crates2(self, &doc));
                }
                parse_cargo_list(&self.run(&["install", "--list"]))
            }
            Kind::Pnpm => return Ok(parse_pnpm_list(self, &self.run(&["list", "-g", "--json"]))),
            Kind::Yarn => parse_yarn_list(&self.run(&["global", "list"])),
            Kind::Uv => parse_uv_list(&self.run(&["tool", "list"])),
            Kind::Pipx => parse_pipx_list(&self.run(&["list", "--json"])),
        };
        Ok(rows
            .into_iter()
            .map(|(n, v)| self.pkg(n, Some(v), None))
            .collect())
    }

    fn outdated(&self) -> Result<Vec<Outdated>> {
        Ok(match self.0 {
            Kind::Pnpm => parse_pnpm_outdated(&self.run(&["outdated", "-g", "--format", "json"])),
            _ => Vec::new(),
        })
    }

    fn search(&self, query: &str) -> Result<Vec<SearchHit>> {
        let query = query.trim();
        if query.is_empty() {
            return Ok(Vec::new());
        }
        match self.0 {
            Kind::Pnpm | Kind::Yarn | Kind::Bun => {
                let url = "https://registry.npmjs.org/-/v1/search";
                Ok(parse_npm_search(&http_get(
                    self,
                    url,
                    &[("text", query), ("size", SEARCH_LIMIT)],
                )?))
            }
            Kind::Cargo => {
                let url = "https://crates.io/api/v1/crates";
                Ok(parse_crates_search(&http_get(
                    self,
                    url,
                    &[("q", query), ("per_page", SEARCH_LIMIT)],
                )?))
            }
            // PyPI has no search API.
            Kind::Uv | Kind::Pipx => Ok(Vec::new()),
        }
    }
}

impl Manager {
    /// Stdout of a read-only listing command, empty when it is missing or times out.
    /// The exit status is ignored: `pnpm outdated` exits 1 when something is outdated.
    fn run(&self, args: &[&str]) -> String {
        let cmd = self.cmd(args);
        let mut command = Command::new(&cmd.program);
        vixist_core::job::no_window(&mut command).args(&cmd.args);
        run_stdout(&mut command, LIST_TIMEOUT).unwrap_or_default()
    }
}

/// Parsed JSON body of a GET to `url` with `query` parameters (URL-encoded by ureq).
fn http_get(m: &Manager, url: &str, query: &[(&str, &str)]) -> Result<Value> {
    let err = |e: ureq::Error| Error::Provider {
        provider: m.id().into(),
        message: format!("search failed: {e}"),
    };
    let agent: ureq::Agent = ureq::Agent::config_builder()
        .timeout_global(Some(HTTP_TIMEOUT))
        .build()
        .into();
    let mut req = agent.get(url).header("User-Agent", USER_AGENT);
    for (k, v) in query {
        req = req.query(*k, *v);
    }
    let body = req
        .call()
        .map_err(err)?
        .body_mut()
        .read_to_string()
        .map_err(err)?;
    Ok(serde_json::from_str(&body)?)
}

/// True when `bin` (or `bin.exe` / `bin.cmd` on Windows) is a file in a `PATH` directory.
fn on_path(bin: &str) -> bool {
    let names: &[String] = &if cfg!(windows) {
        vec![format!("{bin}.exe"), format!("{bin}.cmd")]
    } else {
        vec![bin.to_string()]
    };
    std::env::var_os("PATH").is_some_and(|p| {
        std::env::split_paths(&p).any(|d| names.iter().any(|n| d.join(n).is_file()))
    })
}

/// Stdout of `cmd` when it finishes within `timeout`, whatever its exit status. Kills it otherwise.
fn run_stdout(cmd: &mut Command, timeout: Duration) -> Option<String> {
    let mut child = cmd
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .ok()?;
    let mut stdout = child.stdout.take()?;
    // Read on a thread so a full pipe cannot block the child while we poll.
    let reader = std::thread::spawn(move || {
        let mut s = String::new();
        stdout.read_to_string(&mut s).map(|_| s)
    });
    let start = Instant::now();
    loop {
        match child.try_wait().ok()? {
            Some(_) => break,
            None if start.elapsed() > timeout => {
                let _ = child.kill();
                let _ = child.wait();
                return None;
            }
            None => std::thread::sleep(Duration::from_millis(50)),
        }
    }
    reader.join().ok()?.ok()
}

fn bun_global_dir() -> Option<PathBuf> {
    util::env_path(&["BUN_INSTALL"], || util::home_join(".bun"))
        .map(|b| b.join("install").join("global"))
}

fn str_of(v: &Value) -> Option<String> {
    v.as_str().map(String::from)
}

/// `pnpm list -g --json`: an array of roots, each with a `dependencies` map.
fn parse_pnpm_list(m: &Manager, out: &str) -> Vec<InstalledPackage> {
    let Ok(Value::Array(roots)) = serde_json::from_str::<Value>(out) else {
        return Vec::new();
    };
    roots
        .iter()
        .filter_map(|r| r["dependencies"].as_object())
        .flatten()
        .map(|(name, d)| {
            m.pkg(
                name.clone(),
                str_of(&d["version"]),
                str_of(&d["path"]).map(PathBuf::from),
            )
        })
        .collect()
}

/// `pnpm outdated -g --format json`: `{ name: { current, latest, ... } }`.
fn parse_pnpm_outdated(out: &str) -> Vec<Outdated> {
    let Ok(Value::Object(map)) = serde_json::from_str::<Value>(out) else {
        return Vec::new();
    };
    map.into_iter()
        .filter_map(|(name, d)| {
            Some(Outdated {
                name,
                current: str_of(&d["current"])?,
                latest: str_of(&d["latest"])?,
            })
        })
        .collect()
}

/// Splits `name@version`, keeping a scope's leading `@`.
fn split_at_version(spec: &str) -> Option<(String, String)> {
    let (name, version) = spec.rsplit_once('@')?;
    (!name.is_empty() && !version.is_empty()).then(|| (name.into(), version.into()))
}

/// `yarn global list`: `info "typescript@5.4.5" has binaries:` lines.
fn parse_yarn_list(out: &str) -> Vec<(String, String)> {
    out.lines()
        .filter_map(|l| l.strip_prefix("info \"")?.split_once("\" has binaries"))
        .filter_map(|(spec, _)| split_at_version(spec))
        .collect()
}

/// Bun globals: dependencies of `<global>/package.json`, versions from each installed package.
fn parse_bun(m: &Manager, global: &Path) -> Vec<InstalledPackage> {
    let Ok(doc) = util::read_json(&global.join("package.json")) else {
        return Vec::new();
    };
    let Some(deps) = doc["dependencies"].as_object() else {
        return Vec::new();
    };
    deps.iter()
        .map(|(name, range)| {
            let path = global.join("node_modules").join(name);
            let installed = util::read_json(&path.join("package.json"))
                .ok()
                .and_then(|p| str_of(&p["version"]));
            let version = installed.or_else(|| str_of(range));
            m.pkg(name.clone(), version, Some(path))
        })
        .collect()
}

/// `~/.cargo/.crates2.json`: `installs` keys look like `ripgrep 14.1.0 (registry+https://...)`.
fn parse_crates2(m: &Manager, doc: &Value) -> Vec<InstalledPackage> {
    let Some(installs) = doc["installs"].as_object() else {
        return Vec::new();
    };
    installs
        .keys()
        .filter_map(|k| {
            let mut it = k.split_whitespace();
            Some(m.pkg(it.next()?.into(), it.next().map(String::from), None))
        })
        .collect()
}

/// `cargo install --list`: `ripgrep v14.1.0:` header lines, binaries indented below.
fn parse_cargo_list(out: &str) -> Vec<(String, String)> {
    out.lines()
        .filter(|l| !l.starts_with(char::is_whitespace))
        .filter_map(|l| {
            let (name, rest) = l.split_once(" v")?;
            let version = rest.split([':', ' ']).next()?;
            Some((name.into(), version.into()))
        })
        .collect()
}

/// `uv tool list`: `black v24.4.2` lines, executables as `- black` below.
fn parse_uv_list(out: &str) -> Vec<(String, String)> {
    out.lines()
        .filter_map(|l| {
            let mut it = l.split_whitespace();
            let name = it.next()?;
            let version = it.next()?.strip_prefix('v')?;
            (!name.starts_with('-') && version.starts_with(|c: char| c.is_ascii_digit()))
                .then(|| (name.into(), version.into()))
        })
        .collect()
}

/// `pipx list --json`: `venvs.<name>.metadata.main_package.{package, package_version}`.
fn parse_pipx_list(out: &str) -> Vec<(String, String)> {
    let Ok(doc) = serde_json::from_str::<Value>(out) else {
        return Vec::new();
    };
    let Some(venvs) = doc["venvs"].as_object() else {
        return Vec::new();
    };
    venvs
        .values()
        .filter_map(|v| {
            let main = &v["metadata"]["main_package"];
            Some((str_of(&main["package"])?, str_of(&main["package_version"])?))
        })
        .collect()
}

/// npm registry `/-/v1/search`: `objects[].package.{name, version, description}`.
fn parse_npm_search(doc: &Value) -> Vec<SearchHit> {
    doc["objects"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|o| {
            let p = &o["package"];
            Some(SearchHit {
                cask: false,
                name: str_of(&p["name"])?,
                version: str_of(&p["version"]),
                description: str_of(&p["description"]),
            })
        })
        .collect()
}

/// crates.io `/api/v1/crates`: `crates[].{name, max_stable_version | max_version, description}`.
fn parse_crates_search(doc: &Value) -> Vec<SearchHit> {
    doc["crates"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|c| {
            Some(SearchHit {
                cask: false,
                name: str_of(&c["name"])?,
                version: str_of(&c["max_stable_version"]).or_else(|| str_of(&c["max_version"])),
                description: str_of(&c["description"]).map(|d| d.trim().to_string()),
            })
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    const ALL: [Kind; 6] = [
        Kind::Pnpm,
        Kind::Yarn,
        Kind::Bun,
        Kind::Cargo,
        Kind::Uv,
        Kind::Pipx,
    ];

    fn r(m: &Manager, name: &str, version: Option<&str>) -> PackageRef {
        PackageRef {
            manager: m.id().into(),
            name: name.into(),
            version: version.map(String::from),
            cask: false,
        }
    }

    /// Args of the command, with the Windows `.cmd` suffix stripped from the program.
    fn line(m: &Manager, op: OpKind, name: &str, version: Option<&str>) -> String {
        let c = m.command(op, &r(m, name, version)).unwrap();
        let program = c.program.trim_end_matches(".cmd");
        std::iter::once(program)
            .chain(c.args.iter().map(String::as_str))
            .collect::<Vec<_>>()
            .join(" ")
    }

    #[test]
    fn commands() {
        use OpKind::*;
        let cases: &[(Kind, OpKind, Option<&str>, &str)] = &[
            (Kind::Pnpm, Install, Some("5.4.0"), "pnpm add -g tool@5.4.0"),
            (Kind::Pnpm, Uninstall, None, "pnpm remove -g tool"),
            (Kind::Pnpm, Upgrade, None, "pnpm update -g --latest tool"),
            (Kind::Yarn, Install, None, "yarn global add tool"),
            (Kind::Yarn, Uninstall, None, "yarn global remove tool"),
            (
                Kind::Yarn,
                Upgrade,
                Some("9"),
                "yarn global upgrade tool --latest",
            ),
            (Kind::Bun, Install, Some("1.0.0"), "bun add -g tool@1.0.0"),
            (Kind::Bun, Uninstall, None, "bun remove -g tool"),
            (
                Kind::Cargo,
                Install,
                Some("14.1.0"),
                "cargo install tool --version 14.1.0",
            ),
            (Kind::Cargo, Upgrade, None, "cargo install tool"),
            (Kind::Cargo, Uninstall, None, "cargo uninstall tool"),
            (
                Kind::Uv,
                Install,
                Some("24.4.2"),
                "uv tool install tool==24.4.2",
            ),
            (Kind::Uv, Uninstall, None, "uv tool uninstall tool"),
            (Kind::Uv, Upgrade, None, "uv tool upgrade tool"),
            (Kind::Pipx, Install, None, "pipx install tool"),
            (Kind::Pipx, Uninstall, None, "pipx uninstall tool"),
            (Kind::Pipx, Upgrade, None, "pipx upgrade tool"),
        ];
        for &(k, op, v, want) in cases {
            assert_eq!(line(&Manager(k), op, "tool", v), want);
        }
        assert_eq!(
            line(&Manager(Kind::Pnpm), Install, "@types/node", None),
            "pnpm add -g @types/node"
        );
    }

    #[test]
    fn refuses_bad_input() {
        for k in ALL {
            let m = Manager(k);
            for bad in ["--global-dir=/", "a b", "x;rm", "$(id)", ""] {
                assert!(
                    m.command(OpKind::Install, &r(&m, bad, None)).is_err(),
                    "{bad}"
                );
            }
            assert!(m
                .command(OpKind::Install, &r(&m, "ok", Some("1;x")))
                .is_err());
            assert!(m.command(OpKind::Purge, &r(&m, "ok", None)).is_err());
            let other = PackageRef {
                manager: "npm".into(),
                ..r(&m, "ok", None)
            };
            assert!(m.command(OpKind::Install, &other).is_err());
        }
        let bun = Manager(Kind::Bun);
        assert!(bun.command(OpKind::Upgrade, &r(&bun, "ok", None)).is_err());
        for (k, name) in [
            (Kind::Pnpm, "pnpm"),
            (Kind::Yarn, "yarn"),
            (Kind::Bun, "bun"),
        ] {
            let m = Manager(k);
            assert!(m.command(OpKind::Uninstall, &r(&m, name, None)).is_err());
            assert!(m.command(OpKind::Install, &r(&m, name, None)).is_ok());
        }
    }

    #[test]
    fn missing_binary_is_unavailable() {
        assert!(!on_path("vixist-surely-missing-binary"));
        assert_eq!(
            run_stdout(
                &mut Command::new("vixist-surely-missing-binary"),
                LIST_TIMEOUT
            ),
            None
        );
    }

    #[test]
    fn pnpm_fixtures() {
        let m = Manager(Kind::Pnpm);
        let list = r#"[{"path":"/g/5","dependencies":{
            "typescript":{"from":"typescript","version":"5.4.5","path":"/g/5/node_modules/typescript"},
            "@vue/cli":{"version":"5.0.8"}}}]"#;
        let got = parse_pnpm_list(&m, list);
        assert_eq!(got.len(), 2);
        let ts = got.iter().find(|p| p.name == "typescript").unwrap();
        assert_eq!(ts.version.as_deref(), Some("5.4.5"));
        assert_eq!(ts.manager, "pnpm");
        assert_eq!(ts.path, Some(PathBuf::from("/g/5/node_modules/typescript")));
        assert!(parse_pnpm_list(&m, "[ERROR] not in PATH").is_empty());

        let outdated = r#"{"typescript":{"current":"5.4.5","latest":"5.6.2","wanted":"5.4.5"},
            "broken":{"latest":"1"}}"#;
        assert_eq!(
            parse_pnpm_outdated(outdated),
            [Outdated {
                name: "typescript".into(),
                current: "5.4.5".into(),
                latest: "5.6.2".into()
            }]
        );
        assert!(parse_pnpm_outdated("").is_empty());
    }

    #[test]
    fn yarn_fixture() {
        let out = "yarn global v1.22.22\n\
            info \"typescript@5.4.5\" has binaries:\n   - tsc\n   - tsserver\n\
            info \"@vue/cli@5.0.8\" has binaries:\n   - vue\n\
            Done in 0.12s.\n";
        assert_eq!(
            parse_yarn_list(out),
            [
                ("typescript".to_string(), "5.4.5".to_string()),
                ("@vue/cli".into(), "5.0.8".into())
            ]
        );
    }

    #[test]
    fn bun_fixture() {
        let dir = tempfile::tempdir().unwrap();
        let g = dir.path();
        std::fs::write(
            g.join("package.json"),
            r#"{"dependencies":{"cowsay":"^1.6.0","gone":"^2.0.0"}}"#,
        )
        .unwrap();
        std::fs::create_dir_all(g.join("node_modules/cowsay")).unwrap();
        std::fs::write(
            g.join("node_modules/cowsay/package.json"),
            r#"{"version":"1.6.0"}"#,
        )
        .unwrap();
        let got = parse_bun(&Manager(Kind::Bun), g);
        let v = |n: &str| got.iter().find(|p| p.name == n).unwrap().version.clone();
        assert_eq!(v("cowsay").as_deref(), Some("1.6.0"));
        assert_eq!(v("gone").as_deref(), Some("^2.0.0"));
        assert!(parse_bun(&Manager(Kind::Bun), &g.join("missing")).is_empty());
    }

    #[test]
    fn cargo_fixtures() {
        let m = Manager(Kind::Cargo);
        let doc = json!({"installs": {
            "ripgrep 14.1.0 (registry+https://github.com/rust-lang/crates.io-index)": {"bins": ["rg"]},
            "vx 0.1.0 (path+file:///src/vixist)": {}
        }});
        let mut got: Vec<_> = parse_crates2(&m, &doc)
            .into_iter()
            .map(|p| (p.name, p.version.unwrap()))
            .collect();
        got.sort();
        assert_eq!(
            got,
            [
                ("ripgrep".into(), "14.1.0".into()),
                ("vx".into(), "0.1.0".into())
            ]
        );

        let list = "ripgrep v14.1.0:\n    rg\nvx v0.1.0 (/src/vixist):\n    vx\n";
        assert_eq!(
            parse_cargo_list(list),
            [
                ("ripgrep".to_string(), "14.1.0".to_string()),
                ("vx".into(), "0.1.0".into())
            ]
        );
    }

    #[test]
    fn uv_and_pipx_fixtures() {
        let uv = "black v24.4.2\n- black\n- blackd\nruff v0.5.0 [required: ruff]\n- ruff\n";
        assert_eq!(
            parse_uv_list(uv),
            [
                ("black".to_string(), "24.4.2".to_string()),
                ("ruff".into(), "0.5.0".into())
            ]
        );
        assert!(parse_uv_list("No tools installed\n").is_empty());

        let pipx = r#"{"pipx_spec_version":"0.1","venvs":{"black":{"metadata":
            {"main_package":{"package":"black","package_version":"24.4.2"}}}}}"#;
        assert_eq!(
            parse_pipx_list(pipx),
            [("black".to_string(), "24.4.2".to_string())]
        );
        assert!(parse_pipx_list("").is_empty());
    }

    #[test]
    fn search_fixtures() {
        let npm = json!({"objects": [
            {"package": {"name": "is-number", "version": "7.0.0", "description": "Is it a number"}},
            {"package": {"version": "no name"}}
        ]});
        assert_eq!(
            parse_npm_search(&npm),
            [SearchHit {
                cask: false,
                name: "is-number".into(),
                version: Some("7.0.0".into()),
                description: Some("Is it a number".into())
            }]
        );
        let crates = json!({"crates": [
            {"name": "ripgrep", "max_version": "15.0.0-rc", "max_stable_version": "14.1.0",
             "description": " fast grep \n"},
            {"name": "x", "max_version": "0.1.0", "description": null}
        ]});
        let got = parse_crates_search(&crates);
        assert_eq!(got[0].version.as_deref(), Some("14.1.0"));
        assert_eq!(got[0].description.as_deref(), Some("fast grep"));
        assert_eq!(got[1].version.as_deref(), Some("0.1.0"));
        assert!(parse_npm_search(&json!({})).is_empty());
    }

    #[test]
    fn empty_search_does_no_request() {
        for k in ALL {
            assert!(Manager(k).search("  ").unwrap().is_empty());
        }
    }
}
