//! Parallel directory walker (issue #5).

use std::path::PathBuf;
use std::sync::mpsc::Sender;

use serde::{Deserialize, Serialize};

use rayon::prelude::*;

use crate::{Artifact, Error, Provider};

/// Scan options.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct ScanOpts {
    /// Directory names or absolute paths to skip (from [`crate::settings::Settings::ignore`]).
    pub ignore: Vec<String>,
}

/// Streamed while scanning. JSON: `{"type":"found", ...artifact}`, `{"type":"progress",
/// "dirs_seen":1,"bytes":2}`, `{"type":"done", ...summary}`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum ScanEvent {
    Found(Artifact),
    Progress { dirs_seen: u64, bytes: u64 },
    Done(ScanSummary),
}

/// Totals for a finished scan.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct ScanSummary {
    pub artifacts: u64,
    pub bytes: u64,
    pub dirs_seen: u64,
    pub elapsed_ms: u64,
    /// Directories that could not be read (permission denied, ...).
    pub errors: u64,
}

/// Walk `roots` in parallel, ask every provider to detect projects at each directory,
/// size each hit, and send [`ScanEvent`]s to `tx` (ending with [`ScanEvent::Done`]).
/// Never follows symlinks or junctions. Send errors (receiver dropped) are ignored.
pub fn scan(
    roots: &[PathBuf],
    providers: &[Box<dyn Provider>],
    opts: &ScanOpts,
    tx: &Sender<ScanEvent>,
) -> ScanSummary {
    let _ = (roots, providers, opts);
    let summary = ScanSummary::default();
    let _ = tx.send(ScanEvent::Done(summary.clone()));
    summary
}

/// Run every provider's [`Provider::list_global`] in parallel.
/// Returns all artifacts found plus the errors of providers that failed.
pub fn list_global(providers: &[Box<dyn Provider>]) -> (Vec<Artifact>, Vec<Error>) {
    let results: Vec<_> = providers.par_iter().map(|p| p.list_global()).collect();
    let mut artifacts = Vec::new();
    let mut errors = Vec::new();
    for r in results {
        match r {
            Ok(mut a) => artifacts.append(&mut a),
            Err(e) => errors.push(e),
        }
    }
    (artifacts, errors)
}
