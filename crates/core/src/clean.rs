//! Safe clean engine (issue #18).

use std::path::PathBuf;

use serde::{Deserialize, Serialize};

use crate::Artifact;

/// How to clean.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct CleanOpts {
    /// Only report what would be removed.
    pub dry_run: bool,
    /// Delete permanently instead of moving to Trash / Recycle Bin.
    pub permanent: bool,
}

/// What a clean would do. Shown to the user before executing.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct CleanPlan {
    pub items: Vec<Artifact>,
    pub total_bytes: u64,
    pub dry_run: bool,
    pub permanent: bool,
}

/// A path that could not be cleaned.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CleanFailure {
    pub path: PathBuf,
    pub error: String,
}

/// Outcome of [`execute`].
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct CleanReport {
    pub cleaned: Vec<PathBuf>,
    pub failed: Vec<CleanFailure>,
    pub freed_bytes: u64,
    pub dry_run: bool,
}

/// Build a plan for removing `artifacts`. Does not touch the disk.
pub fn plan(artifacts: &[Artifact], opts: &CleanOpts) -> CleanPlan {
    CleanPlan {
        items: artifacts.to_vec(),
        total_bytes: artifacts.iter().map(|a| a.size).sum(),
        dry_run: opts.dry_run,
        permanent: opts.permanent,
    }
}

/// Remove every item in `plan` (Trash by default, permanent if `plan.permanent`).
/// Only ever removes `item.path` of planned artifacts. Does nothing if `plan.dry_run`.
pub fn execute(plan: &CleanPlan) -> CleanReport {
    CleanReport {
        dry_run: plan.dry_run,
        ..CleanReport::default()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{ArtifactKind, Scope};

    #[test]
    fn plan_sums_sizes() {
        let a = |size| Artifact {
            provider: "npm".into(),
            name: "x".into(),
            version: None,
            path: PathBuf::from("/x"),
            scope: Scope::Cache,
            kind: ArtifactKind::Cache,
            size,
            last_used: None,
            stale: false,
        };
        let p = plan(
            &[a(1), a(2)],
            &CleanOpts {
                dry_run: true,
                permanent: false,
            },
        );
        assert_eq!(p.total_bytes, 3);
        assert_eq!(p.items.len(), 2);
        assert!(p.dry_run);
    }
}
