//! Chocolatey (#45, UAC elevation), winget and scoop (#46) `PackageManager`s.
//!
//! Output parsers are plain functions, compiled and tested on every OS with fixture output.
//! Running the tools only happens on Windows: [`query`] refuses elsewhere, `available()` is
//! false, and [`crate::managers`] registers these managers behind `cfg(windows)`.

mod choco;

pub use choco::Choco;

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
    let mut child = Command::new(program)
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

/// True when `exe` (e.g. `choco.exe`, `scoop.cmd`) is a file in a `PATH` directory.
fn on_path(exe: &str) -> bool {
    std::env::var_os("PATH")
        .is_some_and(|p| std::env::split_paths(&p).any(|d| d.join(exe).is_file()))
}

/// `Some(s)` unless `s` is empty.
fn non_empty(s: &str) -> Option<String> {
    (!s.is_empty()).then(|| s.to_string())
}
