//! npm `PackageManager` (#43): `npm i -g`, `npm uninstall -g`, `npm update -g`,
//! `npm outdated -g --json`, registry search. Never sudo; explain EACCES.

use std::io::Read;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

use vixist_core::{
    CleanCommand, Error, InstalledPackage, OpKind, Outdated, PackageManager, PackageRef, Provider,
    Result, Scope, SearchHit,
};

use crate::util;

const READ_TIMEOUT: Duration = Duration::from_secs(60);
const HTTP_TIMEOUT: Duration = Duration::from_secs(15);
const EACCES_HINT: &str = "npm cannot write to its global folder (EACCES). Do not use sudo: \
     point npm at a folder you own with `npm config set prefix ~/.npm-global` and add \
     ~/.npm-global/bin to PATH";

pub struct NpmManager;

impl PackageManager for NpmManager {
    fn id(&self) -> &'static str {
        "npm"
    }

    fn display_name(&self) -> &'static str {
        "npm"
    }

    fn available(&self) -> bool {
        on_path(&util::node_cmd("npm", &[]).program)
    }

    fn supports(&self, op: OpKind) -> bool {
        op != OpKind::Purge
    }

    fn command(&self, op: OpKind, pkg: &PackageRef) -> Result<CleanCommand> {
        self.validate(pkg)?;
        if matches!(op, OpKind::Uninstall | OpKind::Purge) {
            if let Some(why) = self.protected(pkg) {
                return Err(Error::Refused(why));
            }
        }
        let spec = match &pkg.version {
            Some(v) => format!("{}@{v}", pkg.name),
            None => pkg.name.clone(),
        };
        let cmd = match op {
            OpKind::Install => util::node_cmd("npm", &["install", "-g", &spec]),
            OpKind::Uninstall => util::node_cmd("npm", &["uninstall", "-g", &pkg.name]),
            OpKind::Upgrade => util::node_cmd("npm", &["update", "-g", &pkg.name]),
            OpKind::Purge => return Err(Error::Refused("npm has no purge".into())),
        };
        if let Some(root) = global_root().filter(|r| !writable(r)) {
            return Err(Error::Refused(format!(
                "{EACCES_HINT} ({})",
                root.display()
            )));
        }
        Ok(cmd)
    }

    fn list_installed(&self) -> Result<Vec<InstalledPackage>> {
        // Only the npm in use: every operation runs through it. Other Node installs still show
        // up under global packages.
        let Some(root) = crate::npm::global_roots().into_iter().next() else {
            return Ok(Vec::new());
        };
        Ok(crate::npm::Npm
            .list_global()?
            .into_iter()
            .filter(|a| a.scope == Scope::Global && a.path.starts_with(&root))
            .map(|a| InstalledPackage {
                cask: false,
                manager: "npm".into(),
                name: a.name,
                version: a.version,
                latest: None,
                size: a.size,
                path: Some(a.path),
            })
            .collect())
    }

    fn outdated(&self) -> Result<Vec<Outdated>> {
        let cmd = util::node_cmd("npm", &["outdated", "-g", "--json"]);
        let out = run_capture(&cmd, &[], READ_TIMEOUT)?;
        // npm exits 1 when something is outdated; the JSON on stdout is what counts.
        let fallback = || eacces_hint(&out.stderr).unwrap_or_else(|| out.failure(&cmd.program));
        parse_outdated(&out.stdout).map_err(|e| match e {
            // npm's own `{"error": ...}` report; EACCES still gets the hint.
            Error::Provider { message, .. } => {
                provider_err(eacces_hint(&message).unwrap_or(message))
            }
            _ => provider_err(fallback()),
        })
    }

    fn search(&self, query: &str) -> Result<Vec<SearchHit>> {
        let body = ureq::Agent::config_builder()
            .timeout_global(Some(HTTP_TIMEOUT))
            .build()
            .new_agent()
            .get("https://registry.npmjs.org/-/v1/search")
            .query("text", query)
            .query("size", "20")
            .call()
            .and_then(|mut r| r.body_mut().read_to_vec())
            .map_err(|e| provider_err(format!("npm registry search failed: {e}")))?;
        parse_search(&body)
    }
}

/// [`EACCES_HINT`] when `output` shows npm failed on file permissions.
pub fn eacces_hint(output: &str) -> Option<String> {
    (output.contains("EACCES") || output.contains("EPERM")).then(|| EACCES_HINT.to_string())
}

/// Global `node_modules` from the npm provider, or its prefix when not created yet.
fn global_root() -> Option<PathBuf> {
    let root = crate::npm::global_roots().into_iter().next()?;
    root.ancestors().find(|p| p.is_dir()).map(Path::to_path_buf)
}

/// True when a file can be created in `dir` (owner and ACLs both count).
fn writable(dir: &Path) -> bool {
    // Unique per call: concurrent probes in one process must not collide on create_new.
    static SEQ: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
    let n = SEQ.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
    let probe = dir.join(format!(".vixist-write-check-{}-{n}", std::process::id()));
    let ok = std::fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(&probe)
        .is_ok();
    if ok {
        let _ = std::fs::remove_file(&probe);
    }
    ok
}

/// True when `program` is an executable file in a PATH directory.
pub(crate) fn on_path(program: &str) -> bool {
    std::env::var_os("PATH")
        .is_some_and(|p| std::env::split_paths(&p).any(|d| d.join(program).is_file()))
}

pub(crate) fn provider_err(message: impl Into<String>) -> Error {
    Error::Provider {
        provider: "npm".into(),
        message: message.into(),
    }
}

/// Error attributed to the program's file name (`npm`, `brew`).
fn cmd_err(cmd: &CleanCommand, message: String) -> Error {
    let program = Path::new(&cmd.program).file_stem();
    Error::Provider {
        provider: program.map_or(cmd.program.clone(), |p| p.to_string_lossy().into_owned()),
        message,
    }
}

/// Output of a finished read-only command.
#[derive(Debug)]
pub(crate) struct Captured {
    pub code: Option<i32>,
    pub stdout: String,
    pub stderr: String,
}

impl Captured {
    /// Last stderr line, or the exit code, for an error message.
    pub fn failure(&self, program: &str) -> String {
        let last = self.stderr.lines().rev().find(|l| !l.trim().is_empty());
        match (last, self.code) {
            (Some(l), _) => format!("{program}: {}", l.trim()),
            (None, Some(c)) => format!("{program} exited with code {c}"),
            (None, None) => format!("{program} was killed"),
        }
    }
}

/// Run a read-only `cmd` without a shell, capturing output, killed after `timeout`.
/// Any exit code is returned; callers decide what counts as success.
pub(crate) fn run_capture(
    cmd: &CleanCommand,
    env: &[(&str, &str)],
    timeout: Duration,
) -> Result<Captured> {
    let mut child = vixist_core::job::no_window(&mut Command::new(&cmd.program))
        .args(&cmd.args)
        .envs(env.iter().copied())
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .map_err(|e| cmd_err(cmd, format!("{}: {e}", cmd.program)))?;
    let pipe = |r: Option<Box<dyn Read + Send>>| {
        std::thread::spawn(move || {
            let mut s = String::new();
            if let Some(mut r) = r {
                let _ = r.read_to_string(&mut s);
            }
            s
        })
    };
    let out = pipe(child.stdout.take().map(|r| Box::new(r) as _));
    let err = pipe(child.stderr.take().map(|r| Box::new(r) as _));
    let start = Instant::now();
    let status = loop {
        if let Some(s) = child.try_wait()? {
            break s;
        }
        if start.elapsed() >= timeout {
            let _ = child.kill();
            let _ = child.wait();
            let msg = format!("{} timed out after {}s", cmd.program, timeout.as_secs());
            return Err(cmd_err(cmd, msg));
        }
        std::thread::sleep(Duration::from_millis(20));
    };
    Ok(Captured {
        code: status.code(),
        stdout: out.join().unwrap_or_default(),
        stderr: err.join().unwrap_or_default(),
    })
}

/// `npm outdated -g --json`: `{"name": {"current": "1", "latest": "2", ...}}`.
/// Empty stdout means nothing is outdated.
fn parse_outdated(stdout: &str) -> Result<Vec<Outdated>> {
    if stdout.trim().is_empty() {
        return Ok(Vec::new());
    }
    let v: serde_json::Map<String, serde_json::Value> = serde_json::from_str(stdout)?;
    // On failure (offline, registry down) npm prints `{"error": {"code", "summary"}}`.
    if let Some(e) = v.get("error").filter(|e| e.is_object()) {
        let msg = e["summary"]
            .as_str()
            .or(e["code"].as_str())
            .unwrap_or("unknown error");
        return Err(provider_err(format!("npm outdated failed: {msg}")));
    }
    let mut out: Vec<_> = v
        .into_iter()
        .filter_map(|(name, info)| {
            Some(Outdated {
                name,
                current: info["current"].as_str()?.to_string(),
                latest: info["latest"].as_str()?.to_string(),
            })
        })
        .collect();
    out.sort_by(|a, b| a.name.cmp(&b.name));
    Ok(out)
}

/// Registry search response: `{"objects": [{"package": {"name", "version", "description"}}]}`.
fn parse_search(body: &[u8]) -> Result<Vec<SearchHit>> {
    let v: serde_json::Value = serde_json::from_slice(body)?;
    let str_of = |p: &serde_json::Value, k: &str| p[k].as_str().map(String::from);
    Ok(v["objects"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|o| {
            let p = &o["package"];
            Some(SearchHit {
                cask: false,
                name: str_of(p, "name")?,
                version: str_of(p, "version"),
                description: str_of(p, "description"),
            })
        })
        .collect())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn pkg(name: &str, version: Option<&str>) -> PackageRef {
        PackageRef {
            manager: "npm".into(),
            name: name.into(),
            version: version.map(String::from),
            cask: false,
        }
    }

    fn args(op: OpKind, p: &PackageRef) -> Result<Vec<String>> {
        NpmManager.command(op, p).map(|c| c.args)
    }

    #[test]
    fn builds_commands() {
        // The real global root may be unwritable on a dev machine; only check the args then.
        let Ok(a) = args(OpKind::Install, &pkg("is-number", Some("7.0.0"))) else {
            return;
        };
        assert_eq!(a, ["install", "-g", "is-number@7.0.0"]);
        let p = pkg("@types/node", None);
        assert_eq!(
            args(OpKind::Uninstall, &p).unwrap(),
            ["uninstall", "-g", "@types/node"]
        );
        assert_eq!(
            args(OpKind::Upgrade, &p).unwrap(),
            ["update", "-g", "@types/node"]
        );
        let prog = NpmManager.command(OpKind::Install, &p).unwrap().program;
        assert_eq!(prog, if cfg!(windows) { "npm.cmd" } else { "npm" });
    }

    #[test]
    fn refuses_bad_names_purge_and_protected() {
        assert!(args(OpKind::Install, &pkg("--prefix=/", None)).is_err());
        assert!(args(OpKind::Install, &pkg("a;rm -rf /", None)).is_err());
        assert!(args(OpKind::Install, &pkg("ok", Some("--force"))).is_err());
        assert!(matches!(
            args(OpKind::Uninstall, &pkg("npm", None)),
            Err(Error::Refused(_))
        ));
        assert!(args(OpKind::Purge, &pkg("is-number", None)).is_err());
        assert!(!NpmManager.supports(OpKind::Purge));
        assert!(NpmManager.supports(OpKind::Upgrade));
    }

    #[test]
    fn parses_outdated_fixture() {
        let json = r#"{
          "@aws/agentcore": {"current": "0.24.1", "wanted": "1.7.0", "latest": "1.7.0",
                             "dependent": "global", "location": "/x"},
          "npm": {"current": "11.16.0", "wanted": "12.2.3", "latest": "12.2.3"},
          "missing": {"wanted": "1.0.0", "latest": "1.0.0"}
        }"#;
        let got = parse_outdated(json).unwrap();
        assert_eq!(got.len(), 2);
        assert_eq!(got[0].name, "@aws/agentcore");
        assert_eq!(
            (got[0].current.as_str(), got[0].latest.as_str()),
            ("0.24.1", "1.7.0")
        );
        assert!(parse_outdated("\n").unwrap().is_empty());
        assert!(parse_outdated("npm ERR! oops").is_err());
        // Offline: npm reports the failure as JSON, which must not read as "no updates".
        let offline = r#"{"error": {"code": "ECONNREFUSED", "summary": "request failed"}}"#;
        let e = parse_outdated(offline).unwrap_err().to_string();
        assert!(e.contains("request failed"), "{e}");
    }

    #[test]
    fn parses_search_fixture() {
        let body = br#"{"objects": [
          {"package": {"name": "is-number", "version": "7.0.0", "description": "Returns true"}},
          {"package": {"name": "is-num"}},
          {"package": {}}
        ], "total": 3}"#;
        let got = parse_search(body).unwrap();
        assert_eq!(got.len(), 2);
        assert_eq!(got[0].version.as_deref(), Some("7.0.0"));
        assert_eq!(got[1].description, None);
    }

    #[test]
    fn explains_eacces() {
        let err = "npm ERR! code EACCES\nnpm ERR! syscall mkdir";
        assert!(eacces_hint(err)
            .unwrap()
            .contains("npm config set prefix ~/.npm-global"));
        assert!(eacces_hint("npm ERR! 404").is_none());
    }

    #[test]
    fn write_check() {
        let dir = tempfile::tempdir().unwrap();
        assert!(writable(dir.path()));
        assert!(!writable(&dir.path().join("missing")));
        assert_eq!(std::fs::read_dir(dir.path()).unwrap().count(), 0);
    }

    #[cfg(unix)]
    #[test]
    fn capture_reports_output_exit_code_and_timeout() {
        let cmd = |p: &str, a: &[&str]| CleanCommand {
            program: p.into(),
            args: a.iter().map(|s| s.to_string()).collect(),
        };
        let out = run_capture(&cmd("/bin/echo", &["hi"]), &[], READ_TIMEOUT).unwrap();
        assert_eq!((out.code, out.stdout.as_str()), (Some(0), "hi\n"));
        let out = run_capture(&cmd("/bin/ls", &["/vixist/missing"]), &[], READ_TIMEOUT).unwrap();
        assert_ne!(out.code, Some(0));
        assert!(out.failure("ls").starts_with("ls: "));
        let slow = run_capture(&cmd("/bin/sleep", &["5"]), &[], Duration::from_millis(100));
        assert!(slow.unwrap_err().to_string().contains("timed out"));
        assert!(run_capture(&cmd("/vixist/missing", &[]), &[], READ_TIMEOUT).is_err());
    }

    /// Real install + uninstall of `is-number`. Run with `cargo test -- --ignored npm_smoke`.
    #[test]
    #[ignore = "installs a real npm package"]
    fn npm_smoke() {
        let p = pkg("is-number", None);
        let run = |op| {
            let cmd = NpmManager.command(op, &p).unwrap();
            let out = run_capture(&cmd, &[], Duration::from_secs(300)).unwrap();
            assert_eq!(out.code, Some(0), "{}", out.stderr);
        };
        run(OpKind::Install);
        let listed = |name: &str| {
            NpmManager
                .list_installed()
                .unwrap()
                .iter()
                .any(|i| i.name == name)
        };
        assert!(listed("is-number"));
        run(OpKind::Uninstall);
        assert!(!listed("is-number"));
        assert!(NpmManager
            .search("is-number")
            .unwrap()
            .iter()
            .any(|h| h.name == "is-number"));
        NpmManager.outdated().unwrap();
    }
}
