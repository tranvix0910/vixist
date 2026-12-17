//! Leftover app data after an uninstall (#52).
//!
//! Finds likely leftovers (`~/Library/Application Support/<name>`, `~/Library/Caches/<bundle
//! id>`, `~/Library/Preferences/<bundle id>.plist`, `%APPDATA%\<name>`, `%LOCALAPPDATA%\<name>`).
//! Candidates are only shown; the user ticks each one and they go to the Trash, never
//! permanent delete.
//!
//! Stub: finds nothing yet.

use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

/// One possible leftover path and why it matched.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Leftover {
    pub path: PathBuf,
    /// Human readable reason, e.g. `"Application Support folder named firefox"`.
    pub reason: String,
    pub size: u64,
}

/// Leftover candidates for package `name` (and its macOS `bundle_id` when known),
/// searched under the user's home `home`.
pub fn find(home: &Path, name: &str, bundle_id: Option<&str>) -> Vec<Leftover> {
    let _ = (home, name, bundle_id);
    Vec::new()
}
