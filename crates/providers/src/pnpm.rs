//! pnpm: node_modules and the content-addressable store.

use vixist_core::Provider;

pub struct Pnpm;

impl Provider for Pnpm {
    fn id(&self) -> &'static str {
        "pnpm"
    }

    fn display_name(&self) -> &'static str {
        "pnpm"
    }
}
