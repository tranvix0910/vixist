//! Chocolatey: installed packages and cache.

use vixist_core::Provider;

pub struct Chocolatey;

impl Provider for Chocolatey {
    fn id(&self) -> &'static str {
        "chocolatey"
    }

    fn display_name(&self) -> &'static str {
        "Chocolatey"
    }
}
