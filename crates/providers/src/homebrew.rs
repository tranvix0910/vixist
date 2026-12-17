//! Homebrew: installed formulae, casks and the download cache.

use vixist_core::Provider;

pub struct Homebrew;

impl Provider for Homebrew {
    fn id(&self) -> &'static str {
        "homebrew"
    }

    fn display_name(&self) -> &'static str {
        "Homebrew"
    }
}
