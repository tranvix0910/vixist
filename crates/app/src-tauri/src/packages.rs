//! Package operation commands (M6). Mirrored in `src/lib/api.ts`.
//!
//! Events emitted by `run_operation`: `op://started` (`{id}`), `op://line`
//! (`{id, stream, line}`) and `op://done` (an [`OpRecord`]).
//!
//! Every name is validated here, through `PackageManager::command`, before anything runs.

use std::sync::mpsc;

use serde::Serialize;
use serde_json::json;
use tauri::{AppHandle, Emitter, State};
use vixist_core::cache::ScanCache;
use vixist_core::job::{self, JobEvent, JobRunner, OpRecord};
use vixist_core::validate::validate_query;
use vixist_core::{
    CleanCommand, InstalledPackage, OpKind, Operation, Outdated, PackageManager, SearchHit,
};

pub const EVENT_STARTED: &str = "op://started";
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
    ops: Vec<OpKind>,
    /// True when any operation runs elevated (Chocolatey).
    needs_elevation: bool,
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
        .map(|m| {
            let ops: Vec<_> = ALL_OPS.into_iter().filter(|&op| m.supports(op)).collect();
            ManagerInfo {
                id: m.id(),
                display_name: m.display_name(),
                available: m.available(),
                needs_elevation: ops.iter().any(|&op| m.needs_elevation(op)),
                ops,
            }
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
    // Managers that pass the query to their CLI check it as a name in `search`.
    validate_query(&query).map_err(err)?;
    m.search(query.trim()).map_err(err)
}

/// Exact command line `op` will run. Errors with the reason when the name is invalid, the
/// operation unsupported or the package protected.
#[tauri::command]
pub fn preview_operation(op: Operation) -> CmdResult<String> {
    build(&vixist_providers::managers(), &op).map(|c| job::command_line(&c))
}

/// Queue `op` under its own id; output streams through the `op://` events. When the job
/// ends it is recorded in history and the matching provider's global listing is rescanned.
#[tauri::command]
pub fn run_operation(app: AppHandle, runner: State<'_, JobRunner>, op: Operation) -> CmdResult<()> {
    if op.id.is_empty() {
        return Err("operation id is empty".into());
    }
    let all = vixist_providers::managers();
    let mut cmd = build(&all, &op)?;
    if find(&all, &op.package.manager)?.needs_elevation(op.op) {
        // The preview showed the manager command; this binary relaunches it through UAC.
        let exe = std::env::current_exe().map_err(err)?;
        cmd = crate::elevate::elevated_command(&exe, op.op, &op.package);
    }
    let (tx, rx) = mpsc::channel();
    runner.submit(op, cmd, tx);
    std::thread::spawn(move || {
        // Emit errors only mean the window is gone; keep draining until Done.
        for ev in rx {
            let _ = match ev {
                JobEvent::Started { id } => app.emit(EVENT_STARTED, json!({ "id": id })),
                JobEvent::Line { id, stream, line } => app.emit(
                    EVENT_LINE,
                    json!({ "id": id, "stream": stream, "line": line }),
                ),
                JobEvent::Done(rec) => {
                    if let Err(e) = store(&rec) {
                        eprintln!("vixist: could not record operation {}: {e}", rec.id);
                    }
                    crate::commands::rescan_provider(provider_id(&rec.package.manager));
                    app.emit(EVENT_DONE, &rec)
                }
            };
        }
    });
    Ok(())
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

/// Provider (scan side) whose global listing a manager's operations change.
fn provider_id(manager: &str) -> &str {
    match manager {
        "brew" => "homebrew",
        "choco" => "chocolatey",
        "uv" | "pipx" => "python",
        m => m,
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
fn build(all: &[Box<dyn PackageManager>], req: &Operation) -> CmdResult<CleanCommand> {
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
            return Err(format!("refused: {reason}"));
        }
    }
    m.command(req.op, &req.package).map_err(err)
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

fn store(rec: &OpRecord) -> vixist_core::Result<()> {
    let Some(p) = ScanCache::default_path() else {
        return Ok(());
    };
    job::record(&ScanCache::open(&p)?, rec)
}

#[cfg(test)]
mod tests {
    use super::*;
    use vixist_core::PackageRef;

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

    fn req(op: OpKind, manager: &str, name: &str) -> Operation {
        Operation {
            id: "t".into(),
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

    fn preview(r: &Operation) -> CmdResult<String> {
        build(&all(), r).map(|c| job::command_line(&c))
    }

    #[test]
    fn preview_shows_exact_command() {
        let p = preview(&req(OpKind::Install, "fake", "is-number")).unwrap();
        assert_eq!(p, "fake install is-number");
    }

    #[test]
    fn protected_packages_are_refused() {
        let e = preview(&req(OpKind::Uninstall, "fake", "fake")).unwrap_err();
        assert!(e.contains("needed by fake"), "{e}");
        // Installing or upgrading it is fine.
        assert!(build(&all(), &req(OpKind::Upgrade, "fake", "fake")).is_ok());
    }

    #[test]
    fn invalid_requests_never_build_a_command() {
        for r in [
            req(OpKind::Install, "fake", "--prefix=/"),
            req(OpKind::Install, "fake", "a;b"),
            req(OpKind::Install, "fake", "-g"),
            req(OpKind::Install, "nope", "x"),
            req(OpKind::Purge, "fake", "x"),
        ] {
            assert!(build(&all(), &r).is_err(), "{r:?}");
        }
    }

    #[test]
    fn contract_shapes() {
        let r: Operation = serde_json::from_value(json!({
            "id": "ui-1", "op": "install", "package": {"manager": "npm", "name": "is-number"}
        }))
        .unwrap();
        assert_eq!(r.op, OpKind::Install);
        let all = all();
        let o = outdated(&[all[0].as_ref()]).unwrap();
        assert_eq!(
            serde_json::to_value(&o).unwrap(),
            json!([{"manager": "fake", "name": "a", "current": "1", "latest": "2"}])
        );
        assert_eq!(provider_id("brew"), "homebrew");
        assert_eq!(provider_id("npm"), "npm");
    }

    /// Real end to end run of the commands behind the Packages view: list, outdated, search,
    /// preview, then install + uninstall npm `is-number` (and brew `hello` on macOS) through
    /// the job runner, as run_operation does. `cargo test -p vixist-app -- --ignored e2e`.
    #[test]
    #[ignore = "installs real packages"]
    fn e2e_real_managers() {
        let mut targets = vec![("npm", "is-number")];
        if cfg!(target_os = "macos") {
            targets.push(("brew", "hello"));
        }
        let ids: Vec<_> = list_managers()
            .into_iter()
            .filter(|m| m.available)
            .map(|m| m.id)
            .collect();
        let runner = JobRunner::default();
        let all = vixist_providers::managers();
        for (manager, name) in targets {
            assert!(ids.contains(&manager), "{manager} not available: {ids:?}");
            let has = || {
                list_packages(manager.into())
                    .unwrap()
                    .iter()
                    .any(|p| p.name == name)
            };
            assert!(
                !has(),
                "{manager}:{name} already installed; not touching it"
            );
            list_outdated(Some(manager.into())).unwrap();
            let hits = search_packages(manager.into(), name.into()).unwrap();
            assert!(
                hits.iter().any(|h| h.name == name),
                "{manager}: no hit for {name}"
            );
            for (op, want) in [(OpKind::Install, true), (OpKind::Uninstall, false)] {
                let r = req(op, manager, name);
                println!("{}", preview_operation(r.clone()).unwrap());
                let (tx, rx) = mpsc::channel();
                runner.submit(r, build(&all, &req(op, manager, name)).unwrap(), tx);
                let mut lines = 0;
                let rec = loop {
                    match rx.recv().unwrap() {
                        JobEvent::Line { .. } => lines += 1,
                        JobEvent::Done(rec) => break rec,
                        JobEvent::Started { .. } => {}
                    }
                };
                assert_eq!(rec.outcome, job::Outcome::Succeeded, "{rec:?}");
                assert!(lines > 0, "no live output for {}", rec.command_line);
                assert_eq!(has(), want, "{manager}:{name} after {op:?}");
            }
        }
        let e = preview_operation(req(OpKind::Uninstall, "npm", "npm")).unwrap_err();
        assert!(e.contains("refused"), "{e}");
    }
}
