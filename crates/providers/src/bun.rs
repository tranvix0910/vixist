//! Bun: node_modules and ~/.bun/install/cache.

use vixist_core::Provider;

pub struct Bun;

impl Provider for Bun {
    fn id(&self) -> &'static str {
        "bun"
    }

    fn display_name(&self) -> &'static str {
        "Bun"
    }
}
