//! pnpm: node_modules and the content-addressable store.

use std::path::Path;

use vixist_core::{DirEntryInfo, ProjectHit, Provider};

use crate::util;

pub struct Pnpm;

impl Provider for Pnpm {
    fn id(&self) -> &'static str {
        "pnpm"
    }

    fn display_name(&self) -> &'static str {
        "pnpm"
    }

    fn detect_project(&self, dir: &Path, entries: &[DirEntryInfo]) -> Option<Vec<ProjectHit>> {
        util::node_project_hits(self.id(), dir, entries)
    }
}
