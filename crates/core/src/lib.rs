//! Vixist core: domain model, scanner, sizing, cache and clean engine.
//!
//! This crate must not depend on Tauri. The CLI and the desktop app both call into it.

pub mod cache;
pub mod clean;
pub mod disk;
mod error;
pub mod history;
pub mod job;
pub mod leftovers;
mod model;
mod package;
mod provider;
pub mod safety;
pub mod scan;
pub mod settings;
pub mod size;
pub mod stale;
pub mod validate;

pub use error::{Error, Result};
pub use model::{Artifact, ArtifactKind, Scope};
pub use package::{
    InstalledPackage, OpKind, Operation, Outdated, PackageManager, PackageRef, SearchHit,
};
pub use provider::{CleanCommand, DirEntryInfo, ProjectHit, Provider};
pub use safety::Safety;
