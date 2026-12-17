//! winget: installed packages and caches.

use vixist_core::Provider;

pub struct Winget;

impl Provider for Winget {
    fn id(&self) -> &'static str {
        "winget"
    }

    fn display_name(&self) -> &'static str {
        "winget"
    }
}
