//! Node.js (npm): node_modules, global packages, ~/.npm cache.

use vixist_core::Provider;

pub struct Npm;

impl Provider for Npm {
    fn id(&self) -> &'static str {
        "npm"
    }

    fn display_name(&self) -> &'static str {
        "npm"
    }
}
