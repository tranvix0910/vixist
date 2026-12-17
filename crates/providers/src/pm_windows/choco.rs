//! Chocolatey (#45). `-r` (limit output) prints `name|version` style lines, which are stable
//! across locales. Every operation needs admin rights, so [`Choco::needs_elevation`] is true
//! and the runner relaunches `vx op run` through UAC (see `crates/cli/src/elevate.rs`).
//!
//! Commands target Chocolatey CLI 2.x, where `choco list` lists local packages only
//! (1.x needed `--local-only`).

use vixist_core::{
    CleanCommand, InstalledPackage, OpKind, Outdated, PackageManager, PackageRef, Result, SearchHit,
};

use super::{check, non_empty, query};

pub struct Choco;

impl PackageManager for Choco {
    fn id(&self) -> &'static str {
        "choco"
    }

    fn display_name(&self) -> &'static str {
        "Chocolatey"
    }

    fn available(&self) -> bool {
        cfg!(windows) && super::on_path("choco.exe")
    }

    fn supports(&self, op: OpKind) -> bool {
        op != OpKind::Purge
    }

    fn command(&self, op: OpKind, pkg: &PackageRef) -> Result<CleanCommand> {
        check(self, op, pkg)?;
        let verb = match op {
            OpKind::Install => "install",
            OpKind::Uninstall => "uninstall",
            _ => "upgrade",
        };
        let mut args = vec![verb.to_string(), "-y".into(), pkg.name.clone()];
        if let (Some(v), true) = (&pkg.version, op != OpKind::Uninstall) {
            args.extend(["--version".into(), v.clone()]);
        }
        Ok(CleanCommand {
            program: "choco".into(),
            args,
        })
    }

    fn needs_elevation(&self, _op: OpKind) -> bool {
        true
    }

    fn list_installed(&self) -> Result<Vec<InstalledPackage>> {
        let out = query(self.id(), "choco", &["list", "-r"])?;
        Ok(parse_list(&out)
            .into_iter()
            .map(|h| InstalledPackage {
                cask: false,
                manager: self.id().into(),
                name: h.name,
                version: h.version,
                latest: None,
                size: 0,
                path: None,
            })
            .collect())
    }

    fn outdated(&self) -> Result<Vec<Outdated>> {
        // Exit code 2 means "updates found"; `query` keeps stdout on a non-zero exit.
        Ok(parse_outdated(&query(
            self.id(),
            "choco",
            &["outdated", "-r"],
        )?))
    }

    fn search(&self, query_text: &str) -> Result<Vec<SearchHit>> {
        vixist_core::validate::validate_name(self.id(), query_text)?;
        Ok(parse_list(&query(
            self.id(),
            "choco",
            &["search", "-r", query_text],
        )?))
    }

    fn protected(&self, pkg: &PackageRef) -> Option<String> {
        let own = pkg.name.eq_ignore_ascii_case("chocolatey");
        own.then(|| "chocolatey is Chocolatey itself".into())
            .or_else(|| vixist_core::validate::protected(pkg))
    }
}

/// Pipe-separated fields of each data line with exactly `n` fields. Warnings and banners
/// that slip through `-r` have no `|` or a name with spaces, and are skipped.
fn rows(text: &str, n: usize) -> impl Iterator<Item = Vec<&str>> {
    text.lines()
        .map(|l| l.trim().split('|').map(str::trim).collect::<Vec<_>>())
        .filter(move |f| f.len() == n && !f[0].is_empty() && !f[0].contains(' '))
}

/// `choco list -r` and `choco search -r`: `name|version`.
pub fn parse_list(text: &str) -> Vec<SearchHit> {
    rows(text, 2)
        .map(|f| SearchHit {
            cask: false,
            name: f[0].into(),
            version: non_empty(f[1]),
            description: None,
        })
        .collect()
}

/// `choco outdated -r`: `name|current|available|pinned`. Pinned packages are skipped
/// because `choco upgrade` will not touch them.
pub fn parse_outdated(text: &str) -> Vec<Outdated> {
    rows(text, 4)
        .filter(|f| f[3] != "true")
        .map(|f| Outdated {
            name: f[0].into(),
            current: f[1].into(),
            latest: f[2].into(),
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn pkg(name: &str, version: Option<&str>) -> PackageRef {
        PackageRef {
            manager: "choco".into(),
            name: name.into(),
            version: version.map(String::from),
            cask: false,
        }
    }

    #[test]
    fn parses_list_fixture() {
        let hits = parse_list(include_str!("fixtures/choco_list.txt"));
        assert_eq!(hits.len(), 10);
        assert_eq!(hits[3].name, "7zip");
        assert_eq!(hits[3].version.as_deref(), Some("23.1.0"));
        // Banner and warning lines are not packages.
        assert!(parse_list("Chocolatey v2.2.2\nWARNING: x|y z\n").is_empty());
    }

    #[test]
    fn parses_outdated_fixture_skipping_pinned() {
        let out = parse_outdated(include_str!("fixtures/choco_outdated.txt"));
        let names: Vec<_> = out.iter().map(|o| o.name.as_str()).collect();
        assert_eq!(names, ["git", "git.install", "vscode", "vscode.install"]);
        assert_eq!(out[0].current, "2.43.0");
        assert_eq!(out[0].latest, "2.44.0");
    }

    #[test]
    fn parses_search_fixture() {
        let hits = parse_list(include_str!("fixtures/choco_search.txt"));
        assert_eq!(hits.len(), 6);
        assert_eq!(hits[2].name, "git.portable");
    }

    #[test]
    fn builds_commands() {
        let c = Choco.command(OpKind::Install, &pkg("git", Some("2.44.0")));
        assert_eq!(
            c.unwrap().args,
            ["install", "-y", "git", "--version", "2.44.0"]
        );
        let c = Choco.command(OpKind::Uninstall, &pkg("git", Some("2.44.0")));
        assert_eq!(c.unwrap().args, ["uninstall", "-y", "git"]);
        let c = Choco.command(OpKind::Upgrade, &pkg("git", None)).unwrap();
        assert_eq!(
            (c.program.as_str(), c.args),
            ("choco", vec!["upgrade".into(), "-y".into(), "git".into()])
        );
        assert!(Choco.needs_elevation(OpKind::Install));
    }

    #[test]
    fn refuses_bad_input() {
        assert!(Choco.command(OpKind::Purge, &pkg("git", None)).is_err());
        assert!(Choco
            .command(OpKind::Install, &pkg("--force", None))
            .is_err());
        assert!(Choco
            .command(OpKind::Install, &pkg("git", Some("1 -x")))
            .is_err());
        assert!(Choco
            .command(OpKind::Uninstall, &pkg("chocolatey", None))
            .is_err());
        assert!(Choco
            .command(OpKind::Upgrade, &pkg("chocolatey", None))
            .is_ok());
        assert!(Choco.search("a;b").is_err());
    }
}
