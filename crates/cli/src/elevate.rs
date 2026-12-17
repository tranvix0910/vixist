//! UAC elevation for package managers that need admin rights (Chocolatey, #45).
//!
//! How it fits together:
//! 1. The unelevated side (app or CLI) shows the exact command preview, picks a fresh log
//!    path in the temp dir, and calls [`spawn_elevated`] with its own `vx` executable and
//!    `op run --manager choco --op install --name git --log <file>`. Windows shows the UAC
//!    prompt; declining it returns an error.
//! 2. The elevated `vx op run` (hidden from `--help`) looks the manager up, validates the
//!    package again, builds the command itself and runs it through [`run_logged`]. Every
//!    stdout/stderr line is appended to the log, then one final [`STATUS_KEY`] JSON line.
//! 3. The unelevated side calls [`tail`], which hands each new line to a callback (the job
//!    runner turns them into `JobEvent::Line`) and returns the final [`Status`].
//!
//! This file uses only std, serde_json and windows-sys, so the app can include it with
//! `#[path = "../../../cli/src/elevate.rs"] mod elevate;` without depending on the CLI.
//! The elevated process never receives a command line to run, only a validated package.

use std::fs::{File, OpenOptions};
use std::io::{BufRead, BufReader, Read, Write};
use std::path::Path;
use std::process::{Command, Stdio};
use std::sync::mpsc;
use std::time::{Duration, Instant};

/// Key of the last log line: `{"vx_op_status":{"exit_code":0,"error":null}}`.
pub const STATUS_KEY: &str = "vx_op_status";

/// How the elevated command ended.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Status {
    pub exit_code: Option<i32>,
    pub error: Option<String>,
}

impl Status {
    fn line(&self) -> String {
        serde_json::json!({ STATUS_KEY: { "exit_code": self.exit_code, "error": self.error } })
            .to_string()
    }

    fn parse(line: &str) -> Option<Self> {
        let v: serde_json::Value = serde_json::from_str(line).ok()?;
        let s = v.get(STATUS_KEY)?;
        Some(Self {
            exit_code: s["exit_code"].as_i64().map(|c| c as i32),
            error: s["error"].as_str().map(String::from),
        })
    }
}

/// Run `program args` without a shell, appending its output lines and then the status line
/// to `log`. Kills it after `timeout`. Always writes the status line when `log` opens.
pub fn run_logged(program: &str, args: &[String], log: &Path, timeout: Duration) -> Status {
    let mut file = match OpenOptions::new().create(true).append(true).open(log) {
        Ok(f) => f,
        Err(e) => {
            return Status {
                exit_code: None,
                error: Some(format!("{}: {e}", log.display())),
            }
        }
    };
    let status = run(program, args, timeout, &mut file);
    let _ = writeln!(file, "{}", status.line());
    status
}

/// Write the status line for a run that was refused before anything started.
pub fn log_refused(log: &Path, error: String) -> Status {
    let status = Status {
        exit_code: None,
        error: Some(error),
    };
    if let Ok(mut f) = OpenOptions::new().create(true).append(true).open(log) {
        let _ = writeln!(f, "{}", status.line());
    }
    status
}

fn run(program: &str, args: &[String], timeout: Duration, log: &mut File) -> Status {
    let failed = |error: String| Status {
        exit_code: None,
        error: Some(error),
    };
    let mut child = match Command::new(program)
        .args(args)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
    {
        Ok(c) => c,
        Err(e) => return failed(format!("{program}: {e}")),
    };
    let (tx, rx) = mpsc::channel::<String>();
    let readers: Vec<_> = [
        child
            .stdout
            .take()
            .map(|s| Box::new(s) as Box<dyn Read + Send>),
        child
            .stderr
            .take()
            .map(|s| Box::new(s) as Box<dyn Read + Send>),
    ]
    .into_iter()
    .flatten()
    .map(|r| {
        let tx = tx.clone();
        std::thread::spawn(move || {
            for line in BufReader::new(r).lines().map_while(|l| l.ok()) {
                let _ = tx.send(line);
            }
        })
    })
    .collect();
    drop(tx);
    let start = Instant::now();
    let result = loop {
        while let Ok(line) = rx.try_recv() {
            let _ = writeln!(log, "{line}");
        }
        match child.try_wait() {
            Ok(Some(s)) => break Ok(s),
            Err(e) => break Err(e.to_string()),
            Ok(None) if start.elapsed() >= timeout => {
                let _ = child.kill();
                let _ = child.wait();
                break Err(format!("timed out after {}s", timeout.as_secs()));
            }
            Ok(None) => std::thread::sleep(Duration::from_millis(50)),
        }
    };
    for r in readers {
        let _ = r.join();
    }
    for line in rx.try_iter() {
        let _ = writeln!(log, "{line}");
    }
    match result {
        Ok(s) if s.success() => Status {
            exit_code: s.code(),
            error: None,
        },
        Ok(s) => Status {
            exit_code: s.code(),
            error: Some(format!("{program} exited with {s}")),
        },
        Err(e) => failed(e),
    }
}

/// Follow `log` from the start, passing each output line to `on_line`, until the status line
/// appears. Waits for the file to be created. Errors after `timeout` (the elevated process
/// died or never started).
pub fn tail(
    log: &Path,
    timeout: Duration,
    mut on_line: impl FnMut(&str),
) -> std::io::Result<Status> {
    let start = Instant::now();
    let timed_out = || std::io::Error::new(std::io::ErrorKind::TimedOut, "no status in log");
    let poll = Duration::from_millis(100);
    let mut file = loop {
        match File::open(log) {
            Ok(f) => break f,
            Err(_) if start.elapsed() < timeout => std::thread::sleep(poll),
            Err(_) => return Err(timed_out()),
        }
    };
    let mut pending = String::new();
    let mut buf = Vec::new();
    loop {
        buf.clear();
        file.read_to_end(&mut buf)?;
        pending.push_str(&String::from_utf8_lossy(&buf));
        while let Some(nl) = pending.find('\n') {
            let line: String = pending.drain(..=nl).collect();
            let line = line.trim_end_matches(['\r', '\n']);
            match Status::parse(line) {
                Some(status) => return Ok(status),
                None => on_line(line),
            }
        }
        if start.elapsed() >= timeout {
            return Err(timed_out());
        }
        // The next read_to_end continues where this one stopped; the writer only appends.
        std::thread::sleep(poll);
    }
}

/// Quote one argument for a Windows command line (`CommandLineToArgvW` rules).
pub fn quote_arg(arg: &str) -> String {
    if !arg.is_empty() && !arg.contains([' ', '\t', '"']) {
        return arg.to_string();
    }
    let mut out = String::from('"');
    let mut slashes = 0;
    for c in arg.chars() {
        match c {
            '\\' => slashes += 1,
            // Backslashes before a quote are doubled, and the quote escaped.
            '"' => {
                out.extend(std::iter::repeat_n('\\', slashes + 1));
                slashes = 0;
            }
            _ => slashes = 0,
        }
        out.push(c);
    }
    // Trailing backslashes are doubled so the closing quote stays a quote.
    out.extend(std::iter::repeat_n('\\', slashes));
    out.push('"');
    out
}

/// Launch `exe args` elevated through the UAC prompt (`ShellExecuteExW`, verb `runas`) with
/// a hidden window, and return once it started. Errors when the user declines the prompt.
/// Follow its progress with [`tail`].
#[cfg(windows)]
pub fn spawn_elevated(exe: &Path, args: &[String]) -> std::io::Result<()> {
    let params = args
        .iter()
        .map(|a| quote_arg(a))
        .collect::<Vec<_>>()
        .join(" ");
    win::shell_execute_runas(exe, &params)
}

/// UAC exists on Windows only.
#[cfg(not(windows))]
pub fn spawn_elevated(_exe: &Path, _args: &[String]) -> std::io::Result<()> {
    Err(std::io::Error::new(
        std::io::ErrorKind::Unsupported,
        "elevation is only available on Windows",
    ))
}

#[cfg(windows)]
#[allow(unsafe_code)]
mod win {
    use std::ffi::OsStr;
    use std::os::windows::ffi::OsStrExt;
    use std::path::Path;

    use windows_sys::Win32::UI::Shell::{
        ShellExecuteExW, SEE_MASK_FLAG_NO_UI, SEE_MASK_NOASYNC, SHELLEXECUTEINFOW,
    };
    use windows_sys::Win32::UI::WindowsAndMessaging::SW_HIDE;

    fn wide(s: &OsStr) -> Vec<u16> {
        s.encode_wide().chain(std::iter::once(0)).collect()
    }

    pub fn shell_execute_runas(exe: &Path, params: &str) -> std::io::Result<()> {
        let verb = wide(OsStr::new("runas"));
        let file = wide(exe.as_os_str());
        let params = wide(OsStr::new(params));
        let mut info = SHELLEXECUTEINFOW {
            cbSize: std::mem::size_of::<SHELLEXECUTEINFOW>() as u32,
            fMask: SEE_MASK_NOASYNC | SEE_MASK_FLAG_NO_UI,
            lpVerb: verb.as_ptr(),
            lpFile: file.as_ptr(),
            lpParameters: params.as_ptr(),
            nShow: SW_HIDE,
            ..Default::default()
        };
        // SAFETY: `info` is a correctly sized, initialised SHELLEXECUTEINFOW; every string
        // pointer refers to a NUL-terminated UTF-16 buffer that outlives the call; without
        // SEE_MASK_NOCLOSEPROCESS no handle is returned, so nothing needs closing.
        let ok = unsafe { ShellExecuteExW(&mut info) };
        if ok == 0 {
            // ERROR_CANCELLED (1223) when the user declines the UAC prompt.
            return Err(std::io::Error::last_os_error());
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn quotes_like_command_line_to_argv() {
        assert_eq!(quote_arg("git"), "git");
        assert_eq!(quote_arg(""), "\"\"");
        assert_eq!(
            quote_arg(r"C:\Users\A B\vx.log"),
            r#""C:\Users\A B\vx.log""#
        );
        assert_eq!(quote_arg(r"a b\"), r#""a b\\""#);
        assert_eq!(quote_arg(r#"a"b"#), r#""a\"b""#);
        assert_eq!(quote_arg(r#"a\"b"#), r#""a\\\"b""#);
    }

    #[test]
    fn status_line_round_trips() {
        let s = Status {
            exit_code: Some(1),
            error: Some("x".into()),
        };
        assert_eq!(Status::parse(&s.line()), Some(s));
        assert_eq!(Status::parse("{\"other\":1}"), None);
        assert_eq!(Status::parse("plain output"), None);
    }

    #[cfg(unix)]
    #[test]
    fn run_logged_then_tail() {
        let dir = tempfile::tempdir().unwrap();
        let log = dir.path().join("op.log");
        let args = [
            "-c".to_string(),
            "echo out; echo err >&2; exit 3".to_string(),
        ];
        let st = run_logged("sh", &args, &log, Duration::from_secs(10));
        assert_eq!(st.exit_code, Some(3));
        let mut lines = Vec::new();
        let got = tail(&log, Duration::from_secs(5), |l| lines.push(l.to_string())).unwrap();
        assert_eq!(got, st);
        lines.sort();
        assert_eq!(lines, ["err", "out"]);
    }

    #[test]
    fn tail_times_out_without_status() {
        let dir = tempfile::tempdir().unwrap();
        let log = dir.path().join("op.log");
        std::fs::write(&log, "partial\n").unwrap();
        let mut n = 0;
        assert!(tail(&log, Duration::from_millis(200), |_| n += 1).is_err());
        assert_eq!(n, 1);
        assert!(tail(
            &dir.path().join("missing"),
            Duration::from_millis(150),
            |_| ()
        )
        .is_err());
    }

    #[test]
    fn refused_and_missing_program_write_status() {
        let dir = tempfile::tempdir().unwrap();
        let log = dir.path().join("op.log");
        log_refused(&log, "bad name".into());
        let st = tail(&log, Duration::from_secs(1), |_| ()).unwrap();
        assert_eq!(st.error.as_deref(), Some("bad name"));
        let log2 = dir.path().join("op2.log");
        let st = run_logged("vixist-surely-missing", &[], &log2, Duration::from_secs(1));
        assert!(st.error.is_some());
    }
}
