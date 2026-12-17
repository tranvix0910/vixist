//! Stale project detection (issue #20).

use crate::Artifact;

/// Set [`Artifact::stale`] on project artifacts not used for more than `days` days.
pub fn mark_stale(artifacts: &mut [Artifact], days: u64) {
    let _ = (artifacts, days);
}
