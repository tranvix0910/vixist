//! Vixist core: domain model, scanner, sizing, cache and clean engine.
//!
//! This crate must not depend on Tauri. The CLI and the desktop app both call into it.

pub mod cache;
pub mod clean;
mod error;
mod model;
mod provider;
pub mod scan;
pub mod settings;
pub mod size;
pub mod stale;

pub use error::{Error, Result};
pub use model::{Artifact, ArtifactKind, Scope};
pub use provider::{CleanCommand, DirEntryInfo, ProjectHit, Provider};
