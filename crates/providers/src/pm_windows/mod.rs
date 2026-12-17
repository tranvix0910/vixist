//! Chocolatey (#45, UAC elevation), winget and scoop (#46) `PackageManager`s.
//!
//! Output parsers are plain functions, compiled and tested on every OS with fixture output.
//! Running the tools only happens on Windows: [`query`] refuses elsewhere, `available()` is
//! false, and [`crate::managers`] registers these managers behind `cfg(windows)`.

mod choco;
mod scoop;
mod winget;

pub use choco::Choco;
pub use scoop::Scoop;
pub use winget::Winget;

use std::io::Read;
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

use vixist_core::{Error, OpKind, PackageManager, PackageRef, Result};

/// Read-only queries (`list`, `outdated`, `search`). winget may refresh its source first.
const QUERY_TIMEOUT: Duration = Duration::from_secs(120);

/// Run a read-only query and return its stdout (lossy UTF-8). No shell, stdin closed.
///
/// A non-zero exit is only an error when stdout is empty: `choco outdated` exits 2 when it
/// finds updates and `winget list` exits non-zero when nothing matches.
fn query(manager: &str, program: &str, args: &[&str]) -> Result<String> {
    let fail = |message: String| Error::Provider {
        provider: manager.into(),
        message,
    };
    if !cfg!(windows) {
        return Err(fail("only available on Windows".into()));
    }
    let mut child = vixist_core::job::no_window(&mut Command::new(program))
        .args(args)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .map_err(|e| fail(format!("{program}: {e}")))?;
    let mut stdout = child.stdout.take().expect("stdout is piped");
    let reader = std::thread::spawn(move || {
        let mut buf = Vec::new();
        let _ = stdout.read_to_end(&mut buf);
        buf
    });
    let start = Instant::now();
    let status = loop {
        if let Some(s) = child.try_wait()? {
            break s;
        }
        if start.elapsed() >= QUERY_TIMEOUT {
            let _ = child.kill();
            let _ = child.wait();
            return Err(fail(format!("{program} timed out")));
        }
        std::thread::sleep(Duration::from_millis(50));
    };
    let out = String::from_utf8_lossy(&reader.join().unwrap_or_default()).into_owned();
    if !status.success() && out.trim().is_empty() {
        return Err(fail(format!("{program} exited with {status}")));
    }
    Ok(out)
}

/// Shared preamble of every `command()`: validate, refuse unsupported ops, and refuse to
/// remove protected packages.
fn check(m: &dyn PackageManager, op: OpKind, pkg: &PackageRef) -> Result<()> {
    m.validate(pkg)?;
    if !m.supports(op) {
        return Err(Error::Refused(format!(
            "{} cannot {}",
            m.display_name(),
            format!("{op:?}").to_lowercase()
        )));
    }
    if matches!(op, OpKind::Uninstall | OpKind::Purge) {
        if let Some(reason) = m.protected(pkg) {
            return Err(Error::Refused(reason));
        }
    }
    Ok(())
}

/// Lines of tool output, with progress spinners (text before the last `\r`) and other
/// control characters removed, and trailing spaces trimmed.
fn clean_lines(text: &str) -> impl Iterator<Item = String> + '_ {
    text.lines().map(|l| {
        let l = l.trim_end_matches('\r');
        let l = l.rsplit('\r').next().unwrap_or(l);
        l.chars()
            .filter(|c| !c.is_control())
            .collect::<String>()
            .trim_end()
            .to_string()
    })
}

/// True for a table rule: only `-` and spaces, with at least `--`.
fn is_rule(line: &str) -> bool {
    line.contains("--") && line.chars().all(|c| c == '-' || c == ' ')
}

/// Char offsets where a column starts: each non-space run that follows a space (or the
/// line start).
fn column_starts(line: &str) -> Vec<usize> {
    let mut prev = ' ';
    let mut out = Vec::new();
    for (i, c) in line.chars().enumerate() {
        if c != ' ' && prev == ' ' {
            out.push(i);
        }
        prev = c;
    }
    out
}

/// Cells of the first fixed-width table in `text`.
///
/// Column starts come from the line above the rule (winget: a header with one word per
/// column and a solid rule) or from the rule itself (PowerShell `Format-Table`, as printed by
/// scoop: one dash group per column, so headers may contain spaces). The table ends at a
/// blank line or at a line that does not fit the columns (a footer like "2 upgrades
/// available."): it must reach the second column, and every column it reaches must start
/// right after a space.
/// Offsets are in chars, so double-width (CJK) text in a cell shifts later cells.
fn table(text: &str, starts_from_rule: bool) -> Vec<Vec<String>> {
    let lines: Vec<String> = clean_lines(text).collect();
    let Some(rule) = lines.iter().position(|l| is_rule(l)) else {
        return Vec::new();
    };
    let starts = match (starts_from_rule, rule.checked_sub(1)) {
        (true, _) => column_starts(&lines[rule]),
        (false, Some(h)) => column_starts(&lines[h]),
        (false, None) => return Vec::new(),
    };
    let mut rows = Vec::new();
    for line in &lines[rule + 1..] {
        let chars: Vec<char> = line.chars().collect();
        let reaches = starts.get(1).is_none_or(|&s| chars.len() > s);
        let fits = reaches
            && starts
                .iter()
                .skip(1)
                .all(|&s| s >= chars.len() || chars[s - 1] == ' ');
        if !fits {
            break;
        }
        let cells = starts
            .iter()
            .enumerate()
            .map(|(i, &s)| {
                let end = starts.get(i + 1).copied().unwrap_or(chars.len());
                let cell: String = chars
                    .get(s.min(chars.len())..end.min(chars.len()))
                    .unwrap_or_default()
                    .iter()
                    .collect();
                cell.trim().to_string()
            })
            .collect();
        rows.push(cells);
    }
    rows
}

/// True when `exe` (e.g. `choco.exe`, `scoop.cmd`) is in a `PATH` directory. Uses
/// `symlink_metadata` because `winget.exe` is an app execution alias (a reparse point).
fn on_path(exe: &str) -> bool {
    std::env::var_os("PATH")
        .is_some_and(|p| std::env::split_paths(&p).any(|d| d.join(exe).symlink_metadata().is_ok()))
}

/// `Some(s)` unless `s` is empty.
fn non_empty(s: &str) -> Option<String> {
    (!s.is_empty()).then(|| s.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn table_from_header_stops_at_footer() {
        let text = "\r  - \r\rName  Id   Ver\n----------------\nA b   x.y  1.0\nC     z    2\n2 upgrades available.\n";
        assert_eq!(table(text, false), [["A b", "x.y", "1.0"], ["C", "z", "2"]]);
    }

    #[test]
    fn table_from_rule_allows_spaced_headers() {
        let text = "Name Installed Version Latest\n---- ----------------- ------\ngit  2.43.0            2.44.0\nx    1\n\nmore\n";
        assert_eq!(
            table(text, true),
            [["git", "2.43.0", "2.44.0"], ["x", "1", ""]]
        );
        assert!(table("no table here", true).is_empty());
    }
}
