//! Rust: target/ dirs, cargo home (registry, git) and rustup toolchains.

use vixist_core::Provider;

pub struct Cargo;

impl Provider for Cargo {
    fn id(&self) -> &'static str {
        "cargo"
    }

    fn display_name(&self) -> &'static str {
        "Rust"
    }
}
