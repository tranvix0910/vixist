//! Stale project detection (issue #20).
//!
//! A project's last activity is the newest of: the mtime of its direct root entries
//! (not a deep scan; its own artifact dirs and `.git` are skipped) and the time of
//! the last entry in `.git/logs/HEAD` (last commit, checkout or pull).

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use crate::{Artifact, Scope};

/// Set [`Artifact::stale`] on project artifacts not used for more than `days` days.
/// Fills [`Artifact::last_used`] with the project's last activity when it is unknown.
pub fn mark_stale(artifacts: &mut [Artifact], days: u64) {
    mark_stale_at(artifacts, days, SystemTime::now());
}

fn mark_stale_at(artifacts: &mut [Artifact], days: u64, now: SystemTime) {
    let cutoff = now
        .checked_sub(Duration::from_secs(days.saturating_mul(86_400)))
        .unwrap_or(UNIX_EPOCH);
    let mut by_project: HashMap<PathBuf, Option<SystemTime>> = HashMap::new();
    for i in 0..artifacts.len() {
        let Scope::Project(dir) = &artifacts[i].scope else {
            continue;
        };
        let dir = dir.clone();
        let last = *by_project.entry(dir.clone()).or_insert_with(|| {
            let skip: Vec<&Path> = artifacts
                .iter()
                .filter(|a| a.scope == Scope::Project(dir.clone()))
                .map(|a| a.path.as_path())
                .collect();
            last_activity(&dir, &skip)
        });
        let a = &mut artifacts[i];
        a.last_used = a.last_used.or(last);
        a.stale = a.last_used.is_some_and(|t| t < cutoff);
    }
}

/// Newest of the root entry mtimes (minus `skip` and `.git`) and the last git reflog entry.
fn last_activity(dir: &Path, skip: &[&Path]) -> Option<SystemTime> {
    let files = std::fs::read_dir(dir).ok().into_iter().flatten().flatten();
    let newest_file = files
        .filter(|e| e.file_name() != ".git" && !skip.contains(&e.path().as_path()))
        // symlink_metadata: a link's own mtime, never its target's.
        .filter_map(|e| e.path().symlink_metadata().ok()?.modified().ok())
        .max();
    newest_file.max(last_git_activity(dir))
}

/// Timestamp of the last line of `.git/logs/HEAD`:
/// `<old> <new> <name> <<email>> <unix secs> <tz>\t<message>`.
fn last_git_activity(dir: &Path) -> Option<SystemTime> {
    let log = std::fs::read_to_string(dir.join(".git/logs/HEAD")).ok()?;
    let line = log.lines().rev().find(|l| !l.trim().is_empty())?;
    let head = line.split('\t').next()?;
    let secs: u64 = head.rsplit(' ').nth(1)?.parse().ok()?;
    Some(UNIX_EPOCH + Duration::from_secs(secs))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ArtifactKind;
    use std::fs::{File, FileTimes};

    const DAY: Duration = Duration::from_secs(86_400);

    fn art(path: PathBuf, scope: Scope) -> Artifact {
        Artifact {
            provider: "npm".into(),
            name: "node_modules".into(),
            version: None,
            path,
            scope,
            kind: ArtifactKind::Dependencies,
            size: 0,
            last_used: None,
            stale: false,
            safety: Default::default(),
            safety_reason: String::new(),
        }
    }

    fn set_mtime(path: &Path, t: SystemTime) {
        let f = File::options().write(true).open(path).unwrap();
        f.set_times(FileTimes::new().set_modified(t)).unwrap();
    }

    #[test]
    fn old_project_is_stale_and_recent_is_not() {
        let root = tempfile::tempdir().unwrap();
        let p = root.path();
        let nm = p.join("node_modules");
        std::fs::create_dir(&nm).unwrap();
        std::fs::write(p.join("package.json"), "{}").unwrap();
        let now = SystemTime::now();
        set_mtime(&p.join("package.json"), now - 200 * DAY);

        let mut items = vec![art(nm.clone(), Scope::Project(p.to_path_buf()))];
        // node_modules itself was just created, but it is skipped.
        mark_stale_at(&mut items, 90, now);
        assert!(items[0].stale);

        items[0].last_used = None;
        mark_stale_at(&mut items, 365, now);
        assert!(!items[0].stale);
    }

    #[test]
    fn recent_git_commit_keeps_project_fresh() {
        let root = tempfile::tempdir().unwrap();
        let p = root.path();
        std::fs::write(p.join("Cargo.toml"), "").unwrap();
        let now = SystemTime::now();
        set_mtime(&p.join("Cargo.toml"), now - 200 * DAY);
        std::fs::create_dir_all(p.join(".git/logs")).unwrap();
        let recent = (now - DAY).duration_since(UNIX_EPOCH).unwrap().as_secs();
        std::fs::write(
            p.join(".git/logs/HEAD"),
            format!("0 1 A <a@b> 1000 +0000\tcommit (initial): x\n1 2 A <a@b> {recent} +0700\tcommit: y\n"),
        )
        .unwrap();

        let mut items = vec![art(p.join("target"), Scope::Project(p.to_path_buf()))];
        mark_stale_at(&mut items, 90, now);
        assert!(!items[0].stale);
        assert_eq!(
            items[0].last_used,
            Some(UNIX_EPOCH + Duration::from_secs(recent))
        );
    }

    #[test]
    fn global_and_unknown_are_never_stale() {
        let missing = PathBuf::from("/vixist/does/not/exist");
        let mut items = vec![
            art("/cache".into(), Scope::Cache),
            art(missing.join("node_modules"), Scope::Project(missing)),
        ];
        mark_stale_at(&mut items, 0, SystemTime::now());
        assert!(items.iter().all(|a| !a.stale));
    }
}
