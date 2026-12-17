//! UAC elevation for package managers that need admin rights (Chocolatey, #45).
//!
//! How it fits together:
//! 1. The unelevated side (app or CLI) shows the exact command preview, then queues
//!    [`elevated_command`] in the job runner instead of the manager's command. That runs its
//!    own executable as `op elevate --manager choco --op install --name git`.
//! 2. `op elevate` (still unelevated) picks a fresh log path in the temp dir and starts
//!    `op run ... --log <file>` through [`spawn_elevated`]; Windows shows the UAC prompt.
//!    It then [`tail`]s the log to its stdout, so the runner streams it like any job, and
//!    exits with the manager's exit code.
//! 3. The elevated `op run` looks the manager up, validates the package again, builds the
//!    command itself and runs it through [`run_logged`]. Every stdout/stderr line is
//!    appended to the log, then one final [`STATUS_KEY`] JSON line.
//!
//! Both `vx` and the app binary call [`main`] first thing, so the app needs no `vx` next to
//! it. The app includes this file with `#[path]`. The elevated process never receives a
//! command line to run, only a validated package, and writes only to a new `vx-op-*.log`
//! file directly in the temp dir.

use std::collections::HashMap;
use std::fs::{File, OpenOptions};
use std::io::{BufRead, BufReader, Read, Write};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::mpsc;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use vixist_core::job::JobRunner;
use vixist_core::{CleanCommand, OpKind, PackageRef};

/// Chocolatey exit codes that mean "succeeded, reboot required".
const CHOCO_REBOOT: [i32; 2] = [1641, 3010];

/// Handle `op elevate|run --manager M --op O --name N [--version V] [--log L]` and return
/// the process exit code, or `None` when `args` (without argv\[0\]) is another command.
pub fn main(args: &[String]) -> Option<i32> {
    let [first, mode, rest @ ..] = args else {
        return None;
    };
    if first != "op" {
        return None;
    }
    let result = parse(rest).and_then(|req| match mode.as_str() {
        "elevate" => Ok(elevate(&req)),
        "run" => run_elevated(&req),
        _ => Err(format!("unknown op mode {mode:?}")),
    });
    Some(result.unwrap_or_else(|e| {
        eprintln!("vx op: {e}");
        2
    }))
}

/// The unelevated wrapper the job runner runs for `op` on `pkg` when it needs admin rights.
pub fn elevated_command(exe: &Path, op: OpKind, pkg: &PackageRef) -> CleanCommand {
    let mut args: Vec<String> = ["op", "elevate", "--manager", &pkg.manager, "--op"]
        .map(String::from)
        .into();
    args.push(op_str(op));
    args.extend(["--name".into(), pkg.name.clone()]);
    if let Some(v) = &pkg.version {
        args.extend(["--version".into(), v.clone()]);
    }
    CleanCommand {
        program: exe.to_string_lossy().into_owned(),
        args,
    }
}

#[derive(Debug, PartialEq)]
struct Request {
    pkg: PackageRef,
    op: OpKind,
    log: Option<PathBuf>,
}

fn op_str(op: OpKind) -> String {
    serde_json::to_value(op)
        .ok()
        .and_then(|v| v.as_str().map(String::from))
        .unwrap_or_default()
}

/// `--key value` pairs; every key at most once, unknown keys rejected.
fn parse(args: &[String]) -> Result<Request, String> {
    let mut opts = HashMap::new();
    for pair in args.chunks(2) {
        match pair {
            [k, v] if k.starts_with("--") => {
                if opts.insert(k.as_str(), v.clone()).is_some() {
                    return Err(format!("{k} given twice"));
                }
            }
            _ => return Err(format!("unexpected argument {:?}", pair[0])),
        }
    }
    let mut need = |k: &str| opts.remove(k).ok_or_else(|| format!("missing {k}"));
    let op = serde_json::from_value(serde_json::Value::String(need("--op")?))
        .map_err(|_| "expected install, uninstall, upgrade or purge".to_string())?;
    let req = Request {
        pkg: PackageRef {
            manager: need("--manager")?,
            name: need("--name")?,
            version: opts.remove("--version"),
            cask: false,
        },
        op,
        log: opts.remove("--log").map(PathBuf::from),
    };
    match opts.keys().next() {
        Some(k) => Err(format!("unknown option {k}")),
        None => Ok(req),
    }
}

/// Unelevated half: start `op run` elevated, stream its log to stdout, return its exit code.
fn elevate(req: &Request) -> i32 {
    let fail = |e: String| {
        eprintln!("{e}");
        1
    };
    let exe = match std::env::current_exe() {
        Ok(e) => e,
        Err(e) => return fail(format!("cannot find own executable: {e}")),
    };
    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| d.as_nanos());
    let log = std::env::temp_dir().join(format!("vx-op-{}-{nanos}.log", std::process::id()));
    let mut args = elevated_command(&exe, req.op, &req.pkg).args;
    args[1] = "run".into();
    args.extend(["--log".into(), log.to_string_lossy().into_owned()]);
    if let Err(e) = spawn_elevated(&exe, &args) {
        return fail(format!("administrator rights were not granted: {e}"));
    }
    // A little longer than the elevated side's own timeout, so its status line wins.
    let timeout = JobRunner::DEFAULT_TIMEOUT + Duration::from_secs(60);
    let status = tail(&log, timeout, |l| println!("{l}"));
    let _ = std::fs::remove_file(&log);
    match status {
        Ok(s) => {
            let code = exit_code(&req.pkg.manager, &s);
            match &s.error {
                Some(e) if code != 0 => eprintln!("{e}"),
                _ if code == 0 && s.exit_code != Some(0) => {
                    println!("Succeeded. Restart Windows to finish.")
                }
                _ => {}
            }
            code
        }
        Err(e) => fail(format!("elevated process gave no result: {e}")),
    }
}

/// Exit code for the wrapper: Chocolatey's "reboot required" codes count as success.
fn exit_code(manager: &str, s: &Status) -> i32 {
    match s.exit_code {
        Some(c) if manager == "choco" && CHOCO_REBOOT.contains(&c) => 0,
        Some(c) => c,
        None => 1,
    }
}

/// True for `<temp dir>/vx-op-*.log`: the only file the elevated side writes.
fn log_allowed(log: &Path) -> bool {
    let name = log.file_name().and_then(|n| n.to_str()).unwrap_or_default();
    log.parent() == Some(std::env::temp_dir().as_path())
        && name.starts_with("vx-op-")
        && name.ends_with(".log")
}

/// Elevated half (`op run`). Refuses any log path outside the temp dir before touching it.
fn run_elevated(req: &Request) -> Result<i32, String> {
    let log = req.log.as_deref().ok_or("missing --log")?;
    if !log_allowed(log) {
        return Err(format!("refusing log path {}", log.display()));
    }
    let st = op_run(req.op, &req.pkg, log);
    Ok(st.exit_code.unwrap_or(1))
}

/// Body of `op run`: build the command from the validated package (never from a passed
/// command line), run it and log everything to `log` for the unelevated side to tail.
fn op_run(op: OpKind, pkg: &PackageRef, log: &Path) -> Status {
    let managers = vixist_providers::managers();
    let cmd = managers
        .iter()
        .find(|m| m.id() == pkg.manager)
        .ok_or_else(|| format!("unknown package manager {:?}", pkg.manager))
        .and_then(|m| m.command(op, pkg).map_err(|e| e.to_string()));
    match cmd {
        Ok(cmd) => run_logged(&cmd.program, &cmd.args, log, JobRunner::DEFAULT_TIMEOUT),
        Err(e) => log_refused(log, e),
    }
}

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

/// Run `program args` without a shell, writing its output lines and then the status line
/// to the new file `log`. Kills it after `timeout`. An existing file, symlink or junction at
/// `log` is refused (`create_new`), so the elevated side never writes through a planted link.
pub fn run_logged(program: &str, args: &[String], log: &Path, timeout: Duration) -> Status {
    let mut file = match OpenOptions::new().write(true).create_new(true).open(log) {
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
    if let Ok(mut f) = OpenOptions::new().write(true).create_new(true).open(log) {
        let _ = writeln!(f, "{}", status.line());
    }
    status
}

fn run(program: &str, args: &[String], timeout: Duration, log: &mut File) -> Status {
    let failed = |error: String| Status {
        exit_code: None,
        error: Some(error),
    };
    let mut child = match vixist_core::job::no_window(&mut Command::new(program))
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
#[cfg_attr(not(windows), allow(dead_code))]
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
    fn op_args_round_trip_and_reject_junk() {
        let pkg = PackageRef {
            manager: "choco".into(),
            name: "git".into(),
            version: Some("2.44.0".into()),
            cask: false,
        };
        let cmd = elevated_command(Path::new("/x/vx"), OpKind::Upgrade, &pkg);
        assert_eq!(cmd.args[..2], ["op", "elevate"]);
        let req = parse(&cmd.args[2..]).unwrap();
        assert_eq!((req.op, &req.pkg, req.log), (OpKind::Upgrade, &pkg, None));
        let s = |v: &[&str]| v.iter().map(|a| a.to_string()).collect::<Vec<_>>();
        assert_eq!(main(&s(&["scan", "/tmp"])), None);
        for bad in [
            &["--op", "rm", "--manager", "m", "--name", "n"][..],
            &["--op", "install", "--manager", "m"],
            &[
                "--op",
                "install",
                "--manager",
                "m",
                "--name",
                "n",
                "--cmd",
                "x",
            ],
            &[
                "--op",
                "install",
                "--op",
                "install",
                "--manager",
                "m",
                "--name",
                "n",
            ],
            &["--op"],
        ] {
            assert!(parse(&s(bad)).is_err(), "{bad:?}");
        }
        assert_eq!(main(&s(&["op", "nope", "--op", "install"])), Some(2));
    }

    #[test]
    fn elevated_side_writes_only_new_temp_logs() {
        let tmp = std::env::temp_dir();
        assert!(log_allowed(&tmp.join("vx-op-1-2.log")));
        for bad in [
            tmp.join("other.log"),
            tmp.join("vx-op-1.txt"),
            tmp.join("sub").join("vx-op-1.log"),
            PathBuf::from("/etc/hosts"),
            PathBuf::from(r"C:\Windows\System32\drivers\etc\hosts"),
        ] {
            assert!(!log_allowed(&bad), "{}", bad.display());
        }
        let req = |log: PathBuf| Request {
            pkg: PackageRef {
                manager: "vixist-none".into(),
                name: "x".into(),
                version: None,
                cask: false,
            },
            op: OpKind::Install,
            log: Some(log),
        };
        assert!(run_elevated(&req(PathBuf::from("/etc/hosts"))).is_err());
        // A planted file is never appended to, so it cannot fake or receive output.
        let planted = tmp.join(format!("vx-op-test-{}.log", std::process::id()));
        std::fs::write(&planted, "planted\n").unwrap();
        let st = run_logged(
            "vixist-surely-missing",
            &[],
            &planted,
            Duration::from_secs(1),
        );
        assert!(st.error.is_some());
        assert_eq!(std::fs::read_to_string(&planted).unwrap(), "planted\n");
        std::fs::remove_file(&planted).unwrap();
    }

    #[test]
    fn op_run_refuses_unknown_manager() {
        let dir = tempfile::tempdir().unwrap();
        let log = dir.path().join("op.log");
        let pkg = PackageRef {
            manager: "vixist-none".into(),
            name: "x".into(),
            version: None,
            cask: false,
        };
        let st = op_run(OpKind::Install, &pkg, &log);
        assert!(st.error.unwrap().contains("unknown package manager"));
        assert!(std::fs::read_to_string(&log).unwrap().contains(STATUS_KEY));
    }

    #[test]
    fn choco_reboot_codes_count_as_success() {
        let st = |c| Status {
            exit_code: c,
            error: None,
        };
        assert_eq!(exit_code("choco", &st(Some(3010))), 0);
        assert_eq!(exit_code("choco", &st(Some(1641))), 0);
        assert_eq!(exit_code("choco", &st(Some(1))), 1);
        assert_eq!(exit_code("scoop", &st(Some(3010))), 3010);
        assert_eq!(exit_code("choco", &st(None)), 1);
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
