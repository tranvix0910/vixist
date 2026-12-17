//! Bun: node_modules and ~/.bun/install/cache.

use std::path::Path;

use vixist_core::{DirEntryInfo, ProjectHit, Provider};

use crate::util;

pub struct Bun;

impl Provider for Bun {
    fn id(&self) -> &'static str {
        "bun"
    }

    fn display_name(&self) -> &'static str {
        "Bun"
    }

    fn detect_project(&self, dir: &Path, entries: &[DirEntryInfo]) -> Option<Vec<ProjectHit>> {
        util::node_project_hits(self.id(), dir, entries)
    }
}
