//! Operation job runner (#41): runs a package [`CleanCommand`] without a shell.
//!
//! One running job per manager (the rest queue in submit order), stdout/stderr lines
//! streamed as [`JobEvent::Line`], cancel kills the whole process tree, a per-job timeout.
//! The caller stores each [`JobEvent::Done`] record with [`record`] and rescans afterwards.

use std::collections::{HashMap, VecDeque};
use std::io::{BufRead, BufReader, Read};
use std::process::{Child, Command, Stdio};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::Sender;
use std::sync::{Arc, Mutex};
use std::thread::JoinHandle;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use rusqlite::params;
use serde::{Deserialize, Serialize};

use crate::cache::ScanCache;
use crate::{CleanCommand, OpKind, Operation, PackageRef, Result};

/// Which output stream a line came from. JSON: `"stdout"` / `"stderr"`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Stream {
    Stdout,
    Stderr,
}

/// How a job ended. JSON: snake_case string.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Outcome {
    Succeeded,
    Failed,
    Cancelled,
    TimedOut,
}

/// One finished operation, as streamed in [`JobEvent::Done`] and stored in history.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct OpRecord {
    /// [`Operation::id`].
    pub id: String,
    pub op: OpKind,
    pub package: PackageRef,
    /// Exact command line that ran, from [`command_line`].
    pub command_line: String,
    pub outcome: Outcome,
    /// Process exit code; `None` when it never started, was killed or timed out.
    pub exit_code: Option<i32>,
    pub duration_ms: u64,
    /// Start time in unix seconds.
    pub started_at: u64,
    /// Spawn error or last stderr line when it failed.
    pub error: Option<String>,
}

/// Progress of a job. JSON: `{"type":"line",...}` / `{"type":"done",...}`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum JobEvent {
    /// The job left the queue and its process started.
    Started {
        id: String,
    },
    Line {
        id: String,
        stream: Stream,
        line: String,
    },
    Done(OpRecord),
}

/// Runs operations in background threads. Cheap to share behind an `Arc`.
pub struct JobRunner {
    timeout: Duration,
    state: Arc<Mutex<State>>,
}

struct Job {
    op: Operation,
    cmd: CleanCommand,
    events: Sender<JobEvent>,
}

#[derive(Default)]
struct State {
    /// Waiting jobs per manager. A key exists exactly while that manager's worker runs.
    queues: HashMap<String, VecDeque<Job>>,
    /// Cancel flag of each running job, by id.
    running: HashMap<String, Arc<AtomicBool>>,
}

impl JobRunner {
    /// Default per-job timeout.
    pub const DEFAULT_TIMEOUT: Duration = Duration::from_secs(30 * 60);

    pub fn new(timeout: Duration) -> Self {
        Self {
            timeout,
            state: Arc::default(),
        }
    }

    /// Per-job timeout this runner applies.
    pub fn timeout(&self) -> Duration {
        self.timeout
    }

    /// Queue `cmd` for `op` and return immediately. Jobs for the same manager run one at a
    /// time in submit order. Every event for this job goes to `events`; the last one is
    /// always [`JobEvent::Done`]. `cmd` must come from `PackageManager::command`.
    pub fn submit(&self, op: Operation, cmd: CleanCommand, events: Sender<JobEvent>) {
        let manager = op.package.manager.clone();
        let job = Job { op, cmd, events };
        let mut st = lock(&self.state);
        if let Some(queue) = st.queues.get_mut(&manager) {
            queue.push_back(job);
            return;
        }
        st.queues.insert(manager.clone(), VecDeque::from([job]));
        let (state, timeout) = (Arc::clone(&self.state), self.timeout);
        std::thread::spawn(move || worker(&state, &manager, timeout));
    }

    /// Cancel a queued or running job (kills its process tree). False when `id` is unknown
    /// or already finished.
    pub fn cancel(&self, id: &str) -> bool {
        let mut st = lock(&self.state);
        if let Some(flag) = st.running.get(id) {
            flag.store(true, Ordering::SeqCst);
            return true;
        }
        for queue in st.queues.values_mut() {
            if let Some(i) = queue.iter().position(|j| j.op.id == id) {
                let job = queue.remove(i).expect("index from position");
                let mut rec = new_record(&job);
                rec.outcome = Outcome::Cancelled;
                let _ = job.events.send(JobEvent::Done(rec));
                return true;
            }
        }
        false
    }

    /// Ids of jobs that are queued or running.
    pub fn active(&self) -> Vec<String> {
        let st = lock(&self.state);
        st.running
            .keys()
            .cloned()
            .chain(st.queues.values().flatten().map(|j| j.op.id.clone()))
            .collect()
    }
}

fn lock(state: &Mutex<State>) -> std::sync::MutexGuard<'_, State> {
    state.lock().unwrap_or_else(|e| e.into_inner())
}

/// Drain `manager`'s queue one job at a time, then retire.
fn worker(state: &Mutex<State>, manager: &str, timeout: Duration) {
    loop {
        let flag = Arc::new(AtomicBool::new(false));
        let job = {
            let mut st = lock(state);
            match st.queues.get_mut(manager).and_then(VecDeque::pop_front) {
                Some(job) => {
                    st.running.insert(job.op.id.clone(), Arc::clone(&flag));
                    job
                }
                None => {
                    st.queues.remove(manager);
                    return;
                }
            }
        };
        let rec = run(&job, &flag, timeout);
        lock(state).running.remove(&job.op.id);
        let _ = job.events.send(JobEvent::Done(rec));
    }
}

fn new_record(job: &Job) -> OpRecord {
    OpRecord {
        id: job.op.id.clone(),
        op: job.op.op,
        package: job.op.package.clone(),
        command_line: command_line(&job.cmd),
        outcome: Outcome::Failed,
        exit_code: None,
        duration_ms: 0,
        started_at: SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|d| d.as_secs())
            .unwrap_or(0),
        error: None,
    }
}

fn run(job: &Job, cancel: &AtomicBool, timeout: Duration) -> OpRecord {
    let mut rec = new_record(job);
    if cancel.load(Ordering::SeqCst) {
        rec.outcome = Outcome::Cancelled;
        return rec;
    }
    let mut command = Command::new(&job.cmd.program);
    command
        .args(&job.cmd.args)
        // Never the user's shell dir: a relative spec there could resolve to a local file.
        .current_dir(std::env::temp_dir())
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    // Own process group, so cancel can kill everything the manager started.
    #[cfg(unix)]
    std::os::unix::process::CommandExt::process_group(&mut command, 0);
    no_window(&mut command);
    let start = Instant::now();
    let mut child = match command.spawn() {
        Ok(c) => c,
        Err(e) => {
            rec.error = Some(format!("{}: {e}", job.cmd.program));
            return rec;
        }
    };
    let _ = job.events.send(JobEvent::Started { id: rec.id.clone() });
    let last_err = Arc::new(Mutex::new(None::<String>));
    let readers = [
        child
            .stdout
            .take()
            .map(|o| reader(o, Stream::Stdout, job, None)),
        child
            .stderr
            .take()
            .map(|e| reader(e, Stream::Stderr, job, Some(Arc::clone(&last_err)))),
    ];

    rec.outcome = loop {
        match child.try_wait() {
            Ok(Some(status)) => {
                rec.exit_code = status.code();
                break if status.success() {
                    Outcome::Succeeded
                } else {
                    Outcome::Failed
                };
            }
            Ok(None) if cancel.load(Ordering::SeqCst) => {
                kill_tree(&mut child);
                break Outcome::Cancelled;
            }
            Ok(None) if start.elapsed() >= timeout => {
                kill_tree(&mut child);
                rec.error = Some(format!("timed out after {}s", timeout.as_secs()));
                break Outcome::TimedOut;
            }
            Ok(None) => std::thread::sleep(Duration::from_millis(20)),
            Err(e) => {
                kill_tree(&mut child);
                rec.error = Some(e.to_string());
                break Outcome::Failed;
            }
        }
    };
    // A leftover grandchild may hold the pipes open: give the readers a moment, no more.
    let deadline = Instant::now() + Duration::from_secs(2);
    for r in readers.into_iter().flatten() {
        while !r.is_finished() && Instant::now() < deadline {
            std::thread::sleep(Duration::from_millis(10));
        }
        if r.is_finished() {
            let _ = r.join();
        }
    }
    rec.duration_ms = start.elapsed().as_millis() as u64;
    if rec.outcome == Outcome::Failed && rec.error.is_none() {
        let last = lock_opt(&last_err).take();
        rec.error = last.or_else(|| rec.exit_code.map(|c| format!("exited with code {c}")));
    }
    rec
}

fn lock_opt(m: &Mutex<Option<String>>) -> std::sync::MutexGuard<'_, Option<String>> {
    m.lock().unwrap_or_else(|e| e.into_inner())
}

/// Forward each line of `pipe` as a [`JobEvent::Line`]; non-UTF-8 bytes are replaced.
fn reader(
    pipe: impl Read + Send + 'static,
    stream: Stream,
    job: &Job,
    last: Option<Arc<Mutex<Option<String>>>>,
) -> JoinHandle<()> {
    let (id, events) = (job.op.id.clone(), job.events.clone());
    std::thread::spawn(move || {
        let mut pipe = BufReader::new(pipe);
        let mut buf = Vec::new();
        while matches!(pipe.read_until(b'\n', &mut buf), Ok(n) if n > 0) {
            let line = String::from_utf8_lossy(&buf)
                .trim_end_matches(['\r', '\n'])
                .to_string();
            buf.clear();
            if let Some(last) = &last {
                if !line.trim().is_empty() {
                    *lock_opt(last) = Some(line.clone());
                }
            }
            let ev = JobEvent::Line {
                id: id.clone(),
                stream,
                line,
            };
            if events.send(ev).is_err() {
                break;
            }
        }
    })
}

/// Kill `child` and everything it started. No unsafe code: unix uses `kill` on the
/// process group (killpg), windows `taskkill /T`.
fn kill_tree(child: &mut Child) {
    let pid = child.id().to_string();
    #[cfg(unix)]
    let _ = Command::new("kill")
        .args(["-KILL", "--", &format!("-{pid}")])
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status();
    #[cfg(windows)]
    let _ = no_window(Command::new("taskkill").args(["/T", "/F", "/PID", &pid]))
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status();
    let _ = child.kill();
    let _ = child.wait();
}

/// Keep console children (npm.cmd, winget, choco, taskkill) from opening a window when the
/// GUI app (`windows_subsystem = "windows"`) starts them. No-op elsewhere.
pub fn no_window(command: &mut Command) -> &mut Command {
    #[cfg(windows)]
    let _ = std::os::windows::process::CommandExt::creation_flags(command, 0x0800_0000); // CREATE_NO_WINDOW
    command
}

impl Default for JobRunner {
    fn default() -> Self {
        Self::new(Self::DEFAULT_TIMEOUT)
    }
}

/// Command line shown in previews and history, e.g. `npm uninstall -g is-number`.
/// Arguments with spaces or quotes are shown in single quotes. Display only: never run it.
pub fn command_line(cmd: &CleanCommand) -> String {
    std::iter::once(cmd.program.as_str())
        .chain(cmd.args.iter().map(String::as_str))
        .map(|a| {
            if a.is_empty() || a.contains([' ', '\'', '"', '\t']) {
                format!("'{}'", a.replace('\'', "'\\''"))
            } else {
                a.to_string()
            }
        })
        .collect::<Vec<_>>()
        .join(" ")
}

/// Store a finished operation in the `operations` table of `cache` (replaces the same id).
pub fn record(cache: &ScanCache, rec: &OpRecord) -> Result<()> {
    cache.conn().execute(
        "INSERT OR REPLACE INTO operations (id, manager, started_at, json) VALUES (?1, ?2, ?3, ?4)",
        params![
            rec.id,
            rec.package.manager,
            rec.started_at as i64,
            serde_json::to_string(rec)?
        ],
    )?;
    Ok(())
}

/// Most recent operations first, at most `limit`.
pub fn history(cache: &ScanCache, limit: usize) -> Result<Vec<OpRecord>> {
    let mut stmt = cache.conn().prepare_cached(
        "SELECT json FROM operations ORDER BY started_at DESC, rowid DESC LIMIT ?1",
    )?;
    let rows = stmt.query_map([limit as i64], |r| r.get::<_, String>(0))?;
    rows.map(|json| Ok(serde_json::from_str(&json?)?)).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn command_line_quotes_only_when_needed() {
        let cmd = CleanCommand {
            program: "npm".into(),
            args: vec!["i".into(), "-g".into(), "a b".into(), "it's".into()],
        };
        assert_eq!(command_line(&cmd), r"npm i -g 'a b' 'it'\''s'");
    }

    fn op(id: &str, manager: &str) -> Operation {
        Operation {
            id: id.into(),
            op: OpKind::Install,
            package: PackageRef {
                manager: manager.into(),
                name: "x".into(),
                version: None,
                cask: false,
            },
        }
    }

    /// A fake command running `script` in the platform shell (tests only).
    fn sh(script: &str) -> CleanCommand {
        #[cfg(unix)]
        let (program, flag) = ("sh", "-c");
        #[cfg(windows)]
        let (program, flag) = ("cmd", "/C");
        CleanCommand {
            program: program.into(),
            args: vec![flag.into(), script.into()],
        }
    }

    fn sleep_cmd(secs: u32) -> CleanCommand {
        #[cfg(unix)]
        return sh(&format!("sleep {secs}"));
        #[cfg(windows)]
        return sh(&format!("ping -n {} 127.0.0.1 >NUL", secs + 1));
    }

    fn done(rx: &std::sync::mpsc::Receiver<JobEvent>) -> (Vec<JobEvent>, OpRecord) {
        let mut seen = Vec::new();
        loop {
            match rx.recv_timeout(Duration::from_secs(20)).expect("job event") {
                JobEvent::Done(r) => return (seen, r),
                ev => seen.push(ev),
            }
        }
    }

    #[test]
    fn streams_lines_and_exit_code() {
        let (tx, rx) = std::sync::mpsc::channel();
        JobRunner::default().submit(
            op("1", "npm"),
            sh("echo out1&& 1>&2 echo err1&& exit 3"),
            tx,
        );
        let (seen, rec) = done(&rx);
        let line = |stream, text: &str| JobEvent::Line {
            id: "1".into(),
            stream,
            line: text.into(),
        };
        assert_eq!(seen[0], JobEvent::Started { id: "1".into() });
        assert!(seen.contains(&line(Stream::Stdout, "out1")), "{seen:?}");
        assert!(seen.contains(&line(Stream::Stderr, "err1")), "{seen:?}");
        assert_eq!(rec.outcome, Outcome::Failed);
        assert_eq!(rec.exit_code, Some(3));
        assert_eq!(rec.error.as_deref(), Some("err1"));
    }

    #[test]
    fn spawn_error_is_reported() {
        let (tx, rx) = std::sync::mpsc::channel();
        let cmd = CleanCommand {
            program: "vixist-no-such-program".into(),
            args: vec![],
        };
        JobRunner::default().submit(op("1", "npm"), cmd, tx);
        let (seen, rec) = done(&rx);
        assert!(seen.is_empty());
        assert_eq!(rec.outcome, Outcome::Failed);
        assert!(rec.error.unwrap().contains("vixist-no-such-program"));
    }

    #[test]
    fn same_manager_queues_other_managers_run_in_parallel() {
        let runner = JobRunner::default();
        let (tx, rx) = std::sync::mpsc::channel();
        runner.submit(op("a", "npm"), sleep_cmd(1), tx.clone());
        runner.submit(op("b", "npm"), sh("echo b"), tx.clone());
        runner.submit(op("c", "brew"), sh("echo c"), tx);
        let mut active = runner.active();
        active.sort();
        assert_eq!(active, ["a", "b", "c"]);
        let order: Vec<String> = (0..3)
            .map(|_| loop {
                if let JobEvent::Done(r) = rx.recv_timeout(Duration::from_secs(20)).unwrap() {
                    assert_eq!(r.outcome, Outcome::Succeeded, "{r:?}");
                    break r.id;
                }
            })
            .collect();
        // brew did not wait for npm; npm's second job waited for the first.
        assert_eq!(order, ["c", "a", "b"]);
        assert!(runner.active().is_empty());
    }

    #[test]
    fn cancel_kills_running_and_drops_queued() {
        let runner = JobRunner::default();
        let (tx, rx) = std::sync::mpsc::channel();
        // The child sleep keeps running unless the whole tree is killed.
        runner.submit(op("a", "npm"), sleep_cmd(30), tx.clone());
        runner.submit(op("b", "npm"), sh("echo b"), tx);
        assert!(
            matches!(rx.recv_timeout(Duration::from_secs(20)).unwrap(), JobEvent::Started { id } if id == "a")
        );
        assert!(runner.cancel("b"));
        assert!(runner.cancel("a"));
        let start = Instant::now();
        let mut outcomes: Vec<(String, Outcome)> = (0..2)
            .map(|_| {
                let (_, r) = done(&rx);
                (r.id, r.outcome)
            })
            .collect();
        outcomes.sort_by(|x, y| x.0.cmp(&y.0));
        assert_eq!(
            outcomes,
            [
                ("a".into(), Outcome::Cancelled),
                ("b".into(), Outcome::Cancelled)
            ]
        );
        assert!(start.elapsed() < Duration::from_secs(10));
        assert!(!runner.cancel("a"));
        assert!(!runner.cancel("unknown"));
    }

    #[cfg(unix)]
    #[test]
    fn cancel_kills_grandchildren() {
        let runner = JobRunner::default();
        let (tx, rx) = std::sync::mpsc::channel();
        runner.submit(op("a", "npm"), sh("sleep 30 & echo $!; wait"), tx);
        let pid = loop {
            if let JobEvent::Line { line, .. } = rx.recv_timeout(Duration::from_secs(20)).unwrap() {
                break line;
            }
        };
        assert!(runner.cancel("a"));
        assert_eq!(done(&rx).1.outcome, Outcome::Cancelled);
        let alive = Command::new("kill").args(["-0", &pid]).status().unwrap();
        assert!(!alive.success(), "grandchild {pid} survived");
    }

    #[test]
    fn timeout_kills_job() {
        let runner = JobRunner::new(Duration::from_millis(300));
        let (tx, rx) = std::sync::mpsc::channel();
        runner.submit(op("1", "npm"), sleep_cmd(30), tx);
        let (_, rec) = done(&rx);
        assert_eq!(rec.outcome, Outcome::TimedOut);
        assert!(rec.duration_ms < 10_000, "{}", rec.duration_ms);
    }

    #[test]
    fn history_roundtrip_newest_first() {
        let dir = tempfile::tempdir().unwrap();
        let db = dir.path().join("c.sqlite");
        let cache = ScanCache::open(&db).unwrap();
        let rec = |id: &str, at: u64| OpRecord {
            id: id.into(),
            op: OpKind::Uninstall,
            package: op(id, "npm").package,
            command_line: "npm uninstall -g x".into(),
            outcome: Outcome::Succeeded,
            exit_code: Some(0),
            duration_ms: 5,
            started_at: at,
            error: None,
        };
        record(&cache, &rec("old", 10)).unwrap();
        record(&cache, &rec("new", 20)).unwrap();
        drop(cache);
        let cache = ScanCache::open(&db).unwrap();
        assert_eq!(
            history(&cache, 10).unwrap(),
            [rec("new", 20), rec("old", 10)]
        );
        assert_eq!(history(&cache, 1).unwrap(), [rec("new", 20)]);
    }

    #[test]
    fn event_shape() {
        let ev = JobEvent::Line {
            id: "1".into(),
            stream: Stream::Stderr,
            line: "x".into(),
        };
        assert_eq!(
            serde_json::to_value(&ev).unwrap(),
            serde_json::json!({"type": "line", "id": "1", "stream": "stderr", "line": "x"})
        );
    }
}
