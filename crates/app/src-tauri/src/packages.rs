//! Package operation commands (M6). Mirrored in `src/lib/api.ts`.
//!
//! Events emitted by `run_operation`: `op://line` (`{id, stream, text}`) and `op://done`
//! (`{id, exit_code, duration_ms, cancelled, timed_out, error}`).
//!
//! Every name is validated here, through `PackageManager::command`, before anything runs.

use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::mpsc;

use serde::{Deserialize, Serialize};
use serde_json::json;
use tauri::{AppHandle, Emitter, State};
use vixist_core::cache::ScanCache;
use vixist_core::job::{self, JobEvent, JobRunner, OpRecord, Outcome};
use vixist_core::validate::validate_name;
use vixist_core::{
    CleanCommand, InstalledPackage, OpKind, Operation, Outdated, PackageManager, PackageRef,
    SearchHit,
};

pub const EVENT_LINE: &str = "op://line";
pub const EVENT_DONE: &str = "op://done";

const ALL_OPS: [OpKind; 4] = [
    OpKind::Install,
    OpKind::Uninstall,
    OpKind::Upgrade,
    OpKind::Purge,
];

type CmdResult<T> = Result<T, String>;

#[derive(Debug, Serialize)]
pub struct ManagerInfo {
    id: &'static str,
    display_name: &'static str,
    available: bool,
    supports: Vec<OpKind>,
}

/// An operation the frontend asks for; the backend assigns the id.
#[derive(Debug, Clone, Deserialize)]
pub struct OpRequest {
    op: OpKind,
    package: PackageRef,
}

#[derive(Debug, PartialEq, Serialize)]
pub struct Preview {
    /// Exact command that will run. Empty when `protected_reason` is set.
    command_line: String,
    needs_elevation: bool,
    protected_reason: Option<String>,
}

#[derive(Debug, Serialize)]
pub struct ManagerOutdated {
    manager: &'static str,
    #[serde(flatten)]
    outdated: Outdated,
}

#[tauri::command]
pub fn list_managers() -> Vec<ManagerInfo> {
    vixist_providers::managers()
        .iter()
        .map(|m| ManagerInfo {
            id: m.id(),
            display_name: m.display_name(),
            available: m.available(),
            supports: ALL_OPS.into_iter().filter(|&op| m.supports(op)).collect(),
        })
        .collect()
}

#[tauri::command(async)]
pub fn list_packages(manager: String) -> CmdResult<Vec<InstalledPackage>> {
    let all = vixist_providers::managers();
    find(&all, &manager)?.list_installed().map_err(err)
}

/// Outdated packages of `manager`, or of every available manager (queried in parallel).
#[tauri::command(async)]
pub fn list_outdated(manager: Option<String>) -> CmdResult<Vec<ManagerOutdated>> {
    let all = vixist_providers::managers();
    let picked: Vec<&dyn PackageManager> = match &manager {
        Some(id) => vec![find(&all, id)?],
        None => all
            .iter()
            .map(|m| m.as_ref())
            .filter(|m| m.available())
            .collect(),
    };
    outdated(&picked)
}

#[tauri::command(async)]
pub fn search_packages(manager: String, query: String) -> CmdResult<Vec<SearchHit>> {
    let all = vixist_providers::managers();
    let m = find(&all, &manager)?;
    // The query may end up as a CLI argument, so it follows the package name rules.
    validate_name(m.id(), &query).map_err(err)?;
    m.search(&query).map_err(err)
}

#[tauri::command]
pub fn preview_operation(op: OpRequest) -> CmdResult<Preview> {
    preview(&vixist_providers::managers(), &op)
}

/// Queue `op` and return its id; output streams through the `op://` events.
#[tauri::command]
pub fn run_operation(
    app: AppHandle,
    runner: State<'_, JobRunner>,
    op: OpRequest,
) -> CmdResult<String> {
    let cmd = build(&vixist_providers::managers(), &op)?;
    let id = next_id();
    let (tx, rx) = mpsc::channel();
    runner.submit(
        Operation {
            id: id.clone(),
            op: op.op,
            package: op.package,
        },
        cmd,
        tx,
    );
    std::thread::spawn(move || {
        // Emit errors only mean the window is gone; keep draining until Done.
        for ev in rx {
            let _ = match ev {
                JobEvent::Started { .. } => Ok(()),
                JobEvent::Line { id, stream, line } => app.emit(
                    EVENT_LINE,
                    json!({ "id": id, "stream": stream, "text": line }),
                ),
                JobEvent::Done(rec) => {
                    if let Err(e) = store(&rec) {
                        eprintln!("vixist: could not record operation {}: {e}", rec.id);
                    }
                    app.emit(EVENT_DONE, done_payload(&rec))
                }
            };
        }
    });
    Ok(id)
}

#[tauri::command]
pub fn cancel_operation(runner: State<'_, JobRunner>, id: String) -> bool {
    runner.cancel(&id)
}

/// The 200 most recent operations, newest first.
#[tauri::command(async)]
pub fn operation_history() -> CmdResult<Vec<OpRecord>> {
    match ScanCache::default_path() {
        Some(p) if p.exists() => {
            let cache = ScanCache::open(&p).map_err(err)?;
            job::history(&cache, 200).map_err(err)
        }
        _ => Ok(Vec::new()),
    }
}

fn err(e: impl std::fmt::Display) -> String {
    e.to_string()
}

fn find<'a>(all: &'a [Box<dyn PackageManager>], id: &str) -> CmdResult<&'a dyn PackageManager> {
    all.iter()
        .find(|m| m.id() == id)
        .map(|m| m.as_ref())
        .ok_or_else(|| format!("unknown package manager {id:?}"))
}

/// Validated command for `req`. Errors on unknown or missing managers, unsupported
/// operations, invalid names and protected packages.
fn build(all: &[Box<dyn PackageManager>], req: &OpRequest) -> CmdResult<CleanCommand> {
    let m = find(all, &req.package.manager)?;
    if !m.available() {
        return Err(format!("{} is not installed", m.display_name()));
    }
    if !m.supports(req.op) {
        let op = format!("{:?}", req.op).to_lowercase();
        return Err(format!("{} cannot {op} packages", m.display_name()));
    }
    m.validate(&req.package).map_err(err)?;
    if matches!(req.op, OpKind::Uninstall | OpKind::Purge) {
        if let Some(reason) = m.protected(&req.package) {
            return Err(reason);
        }
    }
    m.command(req.op, &req.package).map_err(err)
}

fn preview(all: &[Box<dyn PackageManager>], req: &OpRequest) -> CmdResult<Preview> {
    let m = find(all, &req.package.manager)?;
    let needs_elevation = m.needs_elevation(req.op);
    m.validate(&req.package).map_err(err)?;
    if matches!(req.op, OpKind::Uninstall | OpKind::Purge) {
        if let Some(reason) = m.protected(&req.package) {
            return Ok(Preview {
                command_line: String::new(),
                needs_elevation,
                protected_reason: Some(reason),
            });
        }
    }
    Ok(Preview {
        command_line: job::command_line(&build(all, req)?),
        needs_elevation,
        protected_reason: None,
    })
}

fn outdated(picked: &[&dyn PackageManager]) -> CmdResult<Vec<ManagerOutdated>> {
    std::thread::scope(|s| {
        let handles: Vec<_> = picked
            .iter()
            .map(|m| (m.id(), s.spawn(|| m.outdated())))
            .collect();
        let mut out = Vec::new();
        for (manager, h) in handles {
            let list = h
                .join()
                .map_err(|_| format!("{manager}: outdated panicked"))?;
            match list {
                Ok(list) => out.extend(
                    list.into_iter()
                        .map(|outdated| ManagerOutdated { manager, outdated }),
                ),
                // One broken manager should not hide the others' updates.
                Err(e) if picked.len() > 1 => eprintln!("vixist: {manager}: {e}"),
                Err(e) => return Err(err(e)),
            }
        }
        Ok(out)
    })
}

fn next_id() -> String {
    static N: AtomicU64 = AtomicU64::new(0);
    let secs = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| d.as_secs());
    format!("op-{secs}-{}", N.fetch_add(1, Ordering::Relaxed))
}

fn done_payload(rec: &OpRecord) -> serde_json::Value {
    json!({
        "id": rec.id,
        "exit_code": rec.exit_code,
        "duration_ms": rec.duration_ms,
        "cancelled": rec.outcome == Outcome::Cancelled,
        "timed_out": rec.outcome == Outcome::TimedOut,
        "error": rec.error,
    })
}

fn store(rec: &OpRecord) -> vixist_core::Result<()> {
    let Some(p) = ScanCache::default_path() else {
        return Ok(());
    };
    job::record(&ScanCache::open(&p)?, rec)
}

#[cfg(test)]
mod tests {
    use super::*;

    struct Fake;
    impl PackageManager for Fake {
        fn id(&self) -> &'static str {
            "fake"
        }
        fn display_name(&self) -> &'static str {
            "Fake"
        }
        fn available(&self) -> bool {
            true
        }
        fn supports(&self, op: OpKind) -> bool {
            op != OpKind::Purge
        }
        fn command(&self, op: OpKind, pkg: &PackageRef) -> vixist_core::Result<CleanCommand> {
            self.validate(pkg)?;
            Ok(CleanCommand {
                program: "fake".into(),
                args: vec![format!("{op:?}").to_lowercase(), pkg.name.clone()],
            })
        }
        fn needs_elevation(&self, op: OpKind) -> bool {
            op == OpKind::Install
        }
        fn list_installed(&self) -> vixist_core::Result<Vec<InstalledPackage>> {
            Ok(Vec::new())
        }
        fn outdated(&self) -> vixist_core::Result<Vec<Outdated>> {
            Ok(vec![Outdated {
                name: "a".into(),
                current: "1".into(),
                latest: "2".into(),
            }])
        }
        fn protected(&self, pkg: &PackageRef) -> Option<String> {
            (pkg.name == "fake").then(|| "needed by fake".into())
        }
    }

    fn req(op: OpKind, manager: &str, name: &str) -> OpRequest {
        OpRequest {
            op,
            package: PackageRef {
                manager: manager.into(),
                name: name.into(),
                version: None,
                cask: false,
            },
        }
    }

    fn all() -> Vec<Box<dyn PackageManager>> {
        vec![Box::new(Fake)]
    }

    #[test]
    fn preview_shows_exact_command() {
        let p = preview(&all(), &req(OpKind::Install, "fake", "is-number")).unwrap();
        assert_eq!(
            p,
            Preview {
                command_line: "fake install is-number".into(),
                needs_elevation: true,
                protected_reason: None,
            }
        );
    }

    #[test]
    fn protected_packages_are_refused() {
        let p = preview(&all(), &req(OpKind::Uninstall, "fake", "fake")).unwrap();
        assert_eq!(p.protected_reason.as_deref(), Some("needed by fake"));
        assert!(p.command_line.is_empty());
        assert!(build(&all(), &req(OpKind::Uninstall, "fake", "fake")).is_err());
        // Installing or upgrading it is fine.
        assert!(build(&all(), &req(OpKind::Upgrade, "fake", "fake")).is_ok());
    }

    #[test]
    fn invalid_requests_never_build_a_command() {
        for r in [
            req(OpKind::Install, "fake", "--prefix=/"),
            req(OpKind::Install, "fake", "a;b"),
            req(OpKind::Install, "nope", "x"),
            req(OpKind::Purge, "fake", "x"),
        ] {
            assert!(build(&all(), &r).is_err(), "{r:?}");
        }
        assert!(preview(&all(), &req(OpKind::Install, "fake", "-g")).is_err());
    }

    #[test]
    fn contract_shapes() {
        let r: OpRequest = serde_json::from_value(json!({
            "op": "install", "package": {"manager": "npm", "name": "is-number"}
        }))
        .unwrap();
        assert_eq!(r.op, OpKind::Install);
        let all = all();
        let o = outdated(&[all[0].as_ref()]).unwrap();
        assert_eq!(
            serde_json::to_value(&o).unwrap(),
            json!([{"manager": "fake", "name": "a", "current": "1", "latest": "2"}])
        );
        let rec = OpRecord {
            id: "op-1".into(),
            op: OpKind::Install,
            package: r.package,
            command_line: "npm i -g is-number".into(),
            outcome: Outcome::Cancelled,
            exit_code: None,
            duration_ms: 5,
            started_at: 0,
            error: None,
        };
        assert_eq!(
            done_payload(&rec),
            json!({"id": "op-1", "exit_code": null, "duration_ms": 5,
                   "cancelled": true, "timed_out": false, "error": null})
        );
        assert_ne!(next_id(), next_id());
    }
}
