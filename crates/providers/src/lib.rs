//! Vixist providers: one module per ecosystem implementing `vixist_core::Provider`.
//!
//! Each provider lives in its own file. Register new ones in [`all`].

pub mod bun;
pub mod cargo;
// Compiled everywhere so its parsing tests run on all OSes; registered on Windows only.
pub mod chocolatey;
pub mod docker;
pub mod go;
#[cfg(target_os = "macos")]
pub mod homebrew;
pub mod java;
pub mod npm;
pub mod pnpm;
pub mod python;
// Compiled everywhere so its parsing tests run on all OSes; registered on Windows only.
pub mod scoop;
pub mod terraform;
pub mod util;
// Compiled everywhere so its parsing tests run on all OSes; registered on Windows only.
pub mod winget;
#[cfg(target_os = "macos")]
pub mod xcode;
pub mod yarn;

use vixist_core::Provider;

/// Every provider available on this OS.
pub fn all() -> Vec<Box<dyn Provider>> {
    vec![
        Box::new(npm::Npm),
        Box::new(pnpm::Pnpm),
        Box::new(yarn::Yarn),
        Box::new(bun::Bun),
        Box::new(terraform::Terraform),
        Box::new(cargo::Cargo),
        Box::new(python::Python),
        Box::new(docker::Docker),
        Box::new(go::Go),
        Box::new(java::Java),
        #[cfg(target_os = "macos")]
        Box::new(homebrew::Homebrew),
        #[cfg(target_os = "macos")]
        Box::new(xcode::Xcode),
        #[cfg(target_os = "windows")]
        Box::new(winget::Winget),
        #[cfg(target_os = "windows")]
        Box::new(scoop::Scoop),
        #[cfg(target_os = "windows")]
        Box::new(chocolatey::Chocolatey),
    ]
}

#[cfg(test)]
mod tests {
    use std::collections::HashSet;

    #[test]
    fn ids_are_unique() {
        let all = super::all();
        let ids: HashSet<_> = all.iter().map(|p| p.id()).collect();
        assert_eq!(ids.len(), all.len());
        assert!(ids.contains("npm"));
    }
}
