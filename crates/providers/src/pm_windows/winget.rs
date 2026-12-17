//! winget (#46). winget has no machine-readable list output, so `list`, `upgrade` and
//! `search` tables are parsed by column offsets taken from the header line.
//!
//! Locale limits: header words are translated, so columns are found by position, not by
//! name: Name, Id, Version are always the first three, and `Available` is the fourth column
//! only in `list` and `upgrade` (`search` has `Match` there, which is ignored). Long names
//! and ids are cut with `…` by winget itself; a cut id is not usable and is skipped for
//! outdated results. Offsets are counted in chars, so double-width (CJK) names shift later
//! columns and those rows may parse wrong. The Microsoft.WinGet.Client PowerShell module has
//! structured output but is not installed by default, so it is not used.
//!
//! Commands always use `--id X -e` so a name never matches another package.

use vixist_core::{
    CleanCommand, InstalledPackage, OpKind, Outdated, PackageManager, PackageRef, Result, SearchHit,
};

use super::{check, non_empty, query, table};

pub struct Winget;

/// Non-interactive flags for every query and operation.
const AGREE: [&str; 2] = ["--accept-source-agreements", "--disable-interactivity"];

impl PackageManager for Winget {
    fn id(&self) -> &'static str {
        "winget"
    }

    fn display_name(&self) -> &'static str {
        "winget"
    }

    fn available(&self) -> bool {
        cfg!(windows) && super::on_path("winget.exe")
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
        let mut args: Vec<String> = [verb, "--id", &pkg.name, "-e"]
            .into_iter()
            .map(String::from)
            .collect();
        // stdin is closed, so any prompt would hang until the timeout.
        args.extend(AGREE.map(String::from));
        if op != OpKind::Uninstall {
            args.push("--accept-package-agreements".into());
        }
        if let (Some(v), true) = (&pkg.version, op == OpKind::Install) {
            args.extend(["--version".into(), v.clone()]);
        }
        Ok(CleanCommand {
            program: "winget".into(),
            args,
        })
    }

    fn list_installed(&self) -> Result<Vec<InstalledPackage>> {
        let out = query(self.id(), "winget", &[&["list"][..], &AGREE].concat())?;
        Ok(parse_list(&out)
            .into_iter()
            .map(|(hit, latest)| InstalledPackage {
                cask: false,
                manager: self.id().into(),
                name: hit.name,
                version: hit.version,
                latest,
                size: 0,
                path: None,
            })
            .collect())
    }

    fn outdated(&self) -> Result<Vec<Outdated>> {
        let out = query(self.id(), "winget", &[&["upgrade"][..], &AGREE].concat())?;
        Ok(parse_outdated(&out))
    }

    fn search(&self, query_text: &str) -> Result<Vec<SearchHit>> {
        vixist_core::validate::validate_name(self.id(), query_text)?;
        let args = [&["search", query_text][..], &AGREE].concat();
        Ok(parse_search(&query(self.id(), "winget", &args)?))
    }

    fn protected(&self, pkg: &PackageRef) -> Option<String> {
        let own = pkg.name.eq_ignore_ascii_case("Microsoft.AppInstaller");
        own.then(|| "Microsoft.AppInstaller is winget itself".into())
            .or_else(|| vixist_core::validate::protected(pkg))
    }
}

/// `winget list`: the Id becomes the name (commands need it) and the display name the
/// description. Returns each hit with its `Available` version, if any.
pub fn parse_list(text: &str) -> Vec<(SearchHit, Option<String>)> {
    table(text, false)
        .into_iter()
        .filter(|r| r.len() >= 3 && !r[1].is_empty())
        .map(|r| {
            let hit = SearchHit {
                cask: false,
                name: r[1].clone(),
                version: non_empty(&r[2]),
                description: non_empty(&r[0]),
            };
            let latest = r.get(3).and_then(|a| non_empty(a));
            (hit, latest)
        })
        .collect()
}

/// `winget upgrade`: rows with a current and an available version and a complete id.
pub fn parse_outdated(text: &str) -> Vec<Outdated> {
    parse_list(text)
        .into_iter()
        .filter(|(h, _)| !h.name.ends_with('…'))
        .filter_map(|(h, latest)| {
            Some(Outdated {
                current: h.version?,
                latest: latest?,
                name: h.name,
            })
        })
        .collect()
}

/// `winget search`: Id as the name, display name as the description.
pub fn parse_search(text: &str) -> Vec<SearchHit> {
    parse_list(text).into_iter().map(|(h, _)| h).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn pkg(name: &str, version: Option<&str>) -> PackageRef {
        PackageRef {
            manager: "winget".into(),
            name: name.into(),
            version: version.map(String::from),
            cask: false,
        }
    }

    #[test]
    fn parses_list_fixture() {
        let rows = parse_list(include_str!("fixtures/winget_list.txt"));
        assert_eq!(rows.len(), 10);
        let (git, latest) = &rows[0];
        assert_eq!(git.name, "Git.Git");
        assert_eq!(git.version.as_deref(), Some("2.43.0"));
        assert_eq!(git.description.as_deref(), Some("Git"));
        assert_eq!(latest.as_deref(), Some("2.44.0"));
        let (redist, latest) = &rows[7];
        assert_eq!(redist.name, "Microsoft.VCRedist.2015+.x64");
        assert_eq!(redist.version.as_deref(), Some("14.38.33135.0"));
        assert_eq!(*latest, None);
        // ARP entries have no source but still parse.
        assert!(rows[8].0.name.starts_with(r"ARP\Machine"));
        assert_eq!(rows[8].0.version.as_deref(), Some("1.6.00.4472"));
    }

    #[test]
    fn parses_upgrade_fixture_without_footer() {
        let out = parse_outdated(include_str!("fixtures/winget_upgrade.txt"));
        let ids: Vec<_> = out.iter().map(|o| o.name.as_str()).collect();
        assert_eq!(
            ids,
            ["Git.Git", "Microsoft.VisualStudioCode", "OpenJS.NodeJS.LTS"]
        );
        assert_eq!(out[2].current, "20.11.0");
        assert_eq!(out[2].latest, "20.11.1");
        assert!(parse_outdated("No installed package found matching input criteria.").is_empty());
    }

    #[test]
    fn parses_search_fixture() {
        let hits = parse_search(include_str!("fixtures/winget_search.txt"));
        assert_eq!(hits.len(), 6);
        assert_eq!(hits[4].name, "Fork.Fork");
        assert_eq!(
            hits[4].description.as_deref(),
            Some("Fork - a fast and friendly git …")
        );
        assert_eq!(hits[4].version.as_deref(), Some("1.93.0"));
    }

    #[test]
    fn builds_commands() {
        let c = Winget
            .command(OpKind::Install, &pkg("Git.Git", Some("2.44.0")))
            .unwrap();
        assert_eq!(
            c.args,
            [
                "install",
                "--id",
                "Git.Git",
                "-e",
                "--accept-source-agreements",
                "--disable-interactivity",
                "--accept-package-agreements",
                "--version",
                "2.44.0"
            ]
        );
        let c = Winget.command(OpKind::Uninstall, &pkg("Git.Git", None));
        let agree = ["--accept-source-agreements", "--disable-interactivity"];
        assert_eq!(
            c.unwrap().args,
            [&["uninstall", "--id", "Git.Git", "-e"][..], &agree].concat()
        );
        let c = Winget.command(OpKind::Upgrade, &pkg("Git.Git", None));
        assert_eq!(
            c.unwrap().args,
            [
                &["upgrade", "--id", "Git.Git", "-e"][..],
                &agree,
                &["--accept-package-agreements"]
            ]
            .concat()
        );
        assert!(!Winget.needs_elevation(OpKind::Install));
    }

    #[test]
    fn refuses_bad_input() {
        assert!(Winget
            .command(OpKind::Purge, &pkg("Git.Git", None))
            .is_err());
        assert!(Winget
            .command(OpKind::Uninstall, &pkg(r"ARP\Machine\X64\{731F}", None))
            .is_err());
        assert!(Winget
            .command(OpKind::Install, &pkg("--source=evil", None))
            .is_err());
        assert!(Winget
            .command(OpKind::Uninstall, &pkg("Microsoft.AppInstaller", None))
            .is_err());
    }
}
