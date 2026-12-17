//! Yarn: node_modules, .yarn/cache and the global cache.

use std::path::Path;

use vixist_core::{DirEntryInfo, ProjectHit, Provider};

use crate::util;

pub struct Yarn;

impl Provider for Yarn {
    fn id(&self) -> &'static str {
        "yarn"
    }

    fn display_name(&self) -> &'static str {
        "Yarn"
    }

    fn detect_project(&self, dir: &Path, entries: &[DirEntryInfo]) -> Option<Vec<ProjectHit>> {
        util::node_project_hits(self.id(), dir, entries)
    }
}
