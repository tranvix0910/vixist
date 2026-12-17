//! Scoop: installed apps and cache.

use vixist_core::Provider;

pub struct Scoop;

impl Provider for Scoop {
    fn id(&self) -> &'static str {
        "scoop"
    }

    fn display_name(&self) -> &'static str {
        "Scoop"
    }
}
