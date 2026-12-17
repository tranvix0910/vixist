//! Operation job runner (#41): runs a package [`CleanCommand`] without a shell.
//!
//! Planned behaviour: one running job per manager (the rest queue), stdout/stderr lines
//! streamed as [`JobEvent::Line`], cancel kills the whole process tree, a timeout, and every
//! finished job recorded in an `operations` table of the [`ScanCache`] database.
//!
//! Stub: [`JobRunner::submit`] does not run anything yet; it reports the job as failed.

use std::sync::mpsc::Sender;
use std::time::Duration;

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
}

impl JobRunner {
    /// Default per-job timeout.
    pub const DEFAULT_TIMEOUT: Duration = Duration::from_secs(30 * 60);

    pub fn new(timeout: Duration) -> Self {
        Self { timeout }
    }

    /// Per-job timeout this runner applies.
    pub fn timeout(&self) -> Duration {
        self.timeout
    }

    /// Queue `cmd` for `op` and return immediately. Jobs for the same manager run one at a
    /// time in submit order. Every event for this job goes to `events`; the last one is
    /// always [`JobEvent::Done`]. `cmd` must come from `PackageManager::command`.
    pub fn submit(&self, op: Operation, cmd: CleanCommand, events: Sender<JobEvent>) {
        let rec = OpRecord {
            id: op.id,
            op: op.op,
            package: op.package,
            command_line: command_line(&cmd),
            outcome: Outcome::Failed,
            exit_code: None,
            duration_ms: 0,
            started_at: 0,
            error: Some("job runner not implemented yet".into()),
        };
        let _ = events.send(JobEvent::Done(rec));
    }

    /// Cancel a queued or running job (kills its process tree). False when `id` is unknown
    /// or already finished.
    pub fn cancel(&self, id: &str) -> bool {
        let _ = id;
        false
    }

    /// Ids of jobs that are queued or running.
    pub fn active(&self) -> Vec<String> {
        Vec::new()
    }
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

/// Store a finished operation in the `operations` table of `cache`.
pub fn record(cache: &ScanCache, rec: &OpRecord) -> Result<()> {
    let _ = (cache, rec);
    Ok(())
}

/// Most recent operations first, at most `limit`.
pub fn history(cache: &ScanCache, limit: usize) -> Result<Vec<OpRecord>> {
    let _ = (cache, limit);
    Ok(Vec::new())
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

    #[test]
    fn stub_submit_reports_done() {
        let (tx, rx) = std::sync::mpsc::channel();
        let op = Operation {
            id: "1".into(),
            op: OpKind::Install,
            package: PackageRef {
                manager: "npm".into(),
                name: "x".into(),
                version: None,
                cask: false,
            },
        };
        let cmd = CleanCommand {
            program: "npm".into(),
            args: vec!["i".into()],
        };
        JobRunner::default().submit(op, cmd, tx);
        let ev = rx.recv().unwrap();
        assert!(matches!(ev, JobEvent::Done(r) if r.command_line == "npm i"));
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
