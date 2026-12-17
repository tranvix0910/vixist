//! Go: module cache (GOMODCACHE) and build cache.

use vixist_core::Provider;

pub struct Go;

impl Provider for Go {
    fn id(&self) -> &'static str {
        "go"
    }

    fn display_name(&self) -> &'static str {
        "Go"
    }
}
