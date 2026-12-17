//! Node.js (npm): node_modules, global packages, ~/.npm cache.

use std::path::Path;

use vixist_core::{DirEntryInfo, ProjectHit, Provider};

use crate::util;

pub struct Npm;

impl Provider for Npm {
    fn id(&self) -> &'static str {
        "npm"
    }

    fn display_name(&self) -> &'static str {
        "npm"
    }

    fn detect_project(&self, dir: &Path, entries: &[DirEntryInfo]) -> Option<Vec<ProjectHit>> {
        util::node_project_hits(self.id(), dir, entries)
    }
}
