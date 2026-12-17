//! scoop (#46). `scoop list`, `scoop status` and `scoop search` print PowerShell
//! `Format-Table` output, parsed by the dash groups of the rule line, so translated or
//! multi-word headers do not matter. The installed version comes from
//! `<root>/apps/<name>/current/manifest.json` when present (exact, never cut by the table),
//! else from the table.
//!
//! Upgrade is `scoop update <name>`; Purge is `scoop uninstall -p <name>` (also removes
//! persisted data). An exact version installs as `scoop install name@version`.

use std::path::PathBuf;

use vixist_core::{
    CleanCommand, InstalledPackage, OpKind, Outdated, PackageManager, PackageRef, Result, SearchHit,
};

use super::{check, non_empty, query, table};
use crate::util::read_json;

pub struct Scoop;

/// Scoop ships `scoop.cmd`/`scoop.ps1` shims only, no `scoop.exe`.
const PROGRAM: &str = if cfg!(windows) { "scoop.cmd" } else { "scoop" };

impl PackageManager for Scoop {
    fn id(&self) -> &'static str {
        "scoop"
    }

    fn display_name(&self) -> &'static str {
        "Scoop"
    }

    fn available(&self) -> bool {
        cfg!(windows) && super::on_path("scoop.cmd")
    }

    fn supports(&self, _op: OpKind) -> bool {
        true
    }

    fn command(&self, op: OpKind, pkg: &PackageRef) -> Result<CleanCommand> {
        check(self, op, pkg)?;
        let name = match (&pkg.version, op) {
            (Some(v), OpKind::Install) => format!("{}@{v}", pkg.name),
            _ => pkg.name.clone(),
        };
        let args: Vec<String> = match op {
            OpKind::Install => vec!["install".into(), name],
            OpKind::Uninstall => vec!["uninstall".into(), name],
            OpKind::Upgrade => vec!["update".into(), name],
            OpKind::Purge => vec!["uninstall".into(), "-p".into(), name],
        };
        Ok(CleanCommand {
            program: PROGRAM.into(),
            args,
        })
    }

    fn list_installed(&self) -> Result<Vec<InstalledPackage>> {
        let out = query(self.id(), PROGRAM, &["list"])?;
        let roots = crate::scoop::roots();
        Ok(parse_list(&out)
            .into_iter()
            .map(|hit| {
                let path = app_dir(&roots, &hit.name);
                let version = path
                    .as_ref()
                    .and_then(|p| manifest_version(&p.join("current").join("manifest.json")))
                    .or(hit.version);
                InstalledPackage {
                    cask: false,
                    manager: self.id().into(),
                    name: hit.name,
                    version,
                    latest: None,
                    size: 0,
                    path,
                }
            })
            .collect())
    }

    fn outdated(&self) -> Result<Vec<Outdated>> {
        Ok(parse_status(&query(self.id(), PROGRAM, &["status"])?))
    }

    fn search(&self, query_text: &str) -> Result<Vec<SearchHit>> {
        vixist_core::validate::validate_name(self.id(), query_text)?;
        Ok(parse_search(&query(
            self.id(),
            PROGRAM,
            &["search", query_text],
        )?))
    }

    fn protected(&self, pkg: &PackageRef) -> Option<String> {
        let own = pkg.name.eq_ignore_ascii_case("scoop");
        own.then(|| "scoop is Scoop itself".into())
            .or_else(|| vixist_core::validate::protected(pkg))
    }
}

/// First `<root>/apps/<name>` that exists.
fn app_dir(roots: &[PathBuf], name: &str) -> Option<PathBuf> {
    roots
        .iter()
        .map(|r| r.join("apps").join(name))
        .find(|p| p.is_dir())
}

/// `version` field of an installed app's manifest.
pub fn manifest_version(path: &std::path::Path) -> Option<String> {
    read_json(path).ok()?["version"].as_str().map(String::from)
}

/// `scoop list`: Name, Version, Source, Updated, Info.
pub fn parse_list(text: &str) -> Vec<SearchHit> {
    table(text, true)
        .into_iter()
        .filter(|r| r.len() >= 2 && !r[0].is_empty())
        .map(|r| SearchHit {
            cask: false,
            name: r[0].clone(),
            version: non_empty(&r[1]),
            description: None,
        })
        .collect()
}

/// `scoop status`: Name, Installed Version, Latest Version, Missing Dependencies, Info.
/// Rows without a latest version (removed manifest, failed check) are skipped, and so are
/// held packages because `scoop update` will not touch them.
pub fn parse_status(text: &str) -> Vec<Outdated> {
    table(text, true)
        .into_iter()
        .filter(|r| r.len() >= 3 && !r[0].is_empty() && !r[2].is_empty())
        .filter(|r| !r.get(4).is_some_and(|i| i.contains("Held package")))
        .map(|r| Outdated {
            name: r[0].clone(),
            current: r[1].clone(),
            latest: r[2].clone(),
        })
        .collect()
}

/// `scoop search`: Name, Version, Source, Binaries. The bucket goes in the description.
pub fn parse_search(text: &str) -> Vec<SearchHit> {
    table(text, true)
        .into_iter()
        .filter(|r| r.len() >= 3 && !r[0].is_empty())
        .map(|r| SearchHit {
            cask: false,
            name: r[0].clone(),
            version: non_empty(&r[1]),
            description: non_empty(&r[2]).map(|b| format!("bucket: {b}")),
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn pkg(name: &str, version: Option<&str>) -> PackageRef {
        PackageRef {
            manager: "scoop".into(),
            name: name.into(),
            version: version.map(String::from),
            cask: false,
        }
    }

    #[test]
    fn parses_list_fixture() {
        let hits = parse_list(include_str!("fixtures/scoop_list.txt"));
        let names: Vec<_> = hits.iter().map(|h| h.name.as_str()).collect();
        assert_eq!(names, ["7zip", "git", "nodejs-lts", "python", "vscode"]);
        assert_eq!(hits[1].version.as_deref(), Some("2.43.0"));
    }

    #[test]
    fn parses_status_fixture() {
        let out = parse_status(include_str!("fixtures/scoop_status.txt"));
        let names: Vec<_> = out.iter().map(|o| o.name.as_str()).collect();
        assert_eq!(names, ["git", "nodejs-lts"]);
        assert_eq!(out[1].current, "20.11.0");
        assert_eq!(out[1].latest, "20.11.1");
        assert!(parse_status("Scoop is up to date.\nEverything is ok!\n").is_empty());
    }

    #[test]
    fn parses_search_fixture() {
        let hits = parse_search(include_str!("fixtures/scoop_search.txt"));
        assert_eq!(hits.len(), 4);
        assert_eq!(hits[1].name, "git-aliases");
        assert_eq!(hits[1].description.as_deref(), Some("bucket: extras"));
    }

    #[test]
    fn reads_version_from_manifest() {
        let tmp = tempfile::tempdir().unwrap();
        let cur = tmp.path().join("apps").join("git").join("current");
        std::fs::create_dir_all(&cur).unwrap();
        std::fs::write(
            cur.join("manifest.json"),
            r#"{"version":"2.43.0.windows.1"}"#,
        )
        .unwrap();
        let dir = app_dir(&[tmp.path().to_path_buf()], "git").unwrap();
        let v = manifest_version(&dir.join("current").join("manifest.json"));
        assert_eq!(v.as_deref(), Some("2.43.0.windows.1"));
        assert!(app_dir(&[tmp.path().to_path_buf()], "missing").is_none());
    }

    #[test]
    fn builds_commands() {
        let c = Scoop.command(OpKind::Install, &pkg("git", Some("2.44.0")));
        assert_eq!(c.unwrap().args, ["install", "git@2.44.0"]);
        let c = Scoop.command(OpKind::Uninstall, &pkg("git", None));
        assert_eq!(c.unwrap().args, ["uninstall", "git"]);
        let c = Scoop.command(OpKind::Upgrade, &pkg("git", None));
        assert_eq!(c.unwrap().args, ["update", "git"]);
        let c = Scoop.command(OpKind::Purge, &pkg("git", None)).unwrap();
        assert_eq!(c.args, ["uninstall", "-p", "git"]);
        assert_eq!(c.program, PROGRAM);
    }

    #[test]
    fn refuses_bad_input() {
        assert!(Scoop.command(OpKind::Install, &pkg("-g", None)).is_err());
        assert!(Scoop.command(OpKind::Purge, &pkg("scoop", None)).is_err());
        assert!(Scoop.command(OpKind::Upgrade, &pkg("scoop", None)).is_ok());
    }
}
