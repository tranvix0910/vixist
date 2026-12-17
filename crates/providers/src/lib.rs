//! Vixist providers: one module per ecosystem implementing `vixist_core::Provider`.
//!
//! Each provider lives in its own file. Register new ones in [`all`].
//! Package managers (M6) live in `pm_*.rs` files and are registered in [`managers`].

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
#[cfg(target_os = "macos")]
pub mod pm_brew;
pub mod pm_more;
pub mod pm_npm;
// Parsers compile everywhere so their tests run on all OSes; managers register on Windows only.
pub mod pm_windows;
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

use vixist_core::{PackageManager, Provider};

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

/// Every package manager compiled for this OS, installed or not (check `available()`).
/// Add one line per manager.
pub fn managers() -> Vec<Box<dyn PackageManager>> {
    use pm_more::{Kind, Manager};
    vec![
        Box::new(pm_npm::NpmManager),
        #[cfg(target_os = "macos")]
        Box::new(pm_brew::BrewManager),
        #[cfg(windows)]
        Box::new(pm_windows::Choco),
        #[cfg(windows)]
        Box::new(pm_windows::Winget),
        #[cfg(windows)]
        Box::new(pm_windows::Scoop),
        Box::new(Manager(Kind::Pnpm)),
        Box::new(Manager(Kind::Yarn)),
        Box::new(Manager(Kind::Bun)),
        Box::new(Manager(Kind::Cargo)),
        Box::new(Manager(Kind::Uv)),
        Box::new(Manager(Kind::Pipx)),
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

    #[test]
    fn manager_ids_are_unique() {
        let all = super::managers();
        let ids: HashSet<_> = all.iter().map(|m| m.id()).collect();
        assert_eq!(ids.len(), all.len());
    }
}
