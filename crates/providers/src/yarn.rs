//! Yarn: node_modules, .yarn/cache and the global cache.

use vixist_core::Provider;

pub struct Yarn;

impl Provider for Yarn {
    fn id(&self) -> &'static str {
        "yarn"
    }

    fn display_name(&self) -> &'static str {
        "Yarn"
    }
}
