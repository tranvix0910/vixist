//! Package management model (M6): operations on global packages through each manager's own CLI.
//!
//! Separate from the read-only [`crate::Provider`]. A [`PackageManager`] never runs anything
//! itself: it validates a [`PackageRef`] and builds the exact [`CleanCommand`] for an
//! operation. [`crate::job`] runs it without a shell after the user saw the preview.

use std::path::PathBuf;

use serde::{Deserialize, Serialize};

use crate::{CleanCommand, Result};

/// What to do with a package. JSON: `"install"`, `"uninstall"`, `"upgrade"`, `"purge"`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum OpKind {
    Install,
    Uninstall,
    Upgrade,
    /// Uninstall and remove the package's data (`brew uninstall --zap`, `scoop uninstall -p`).
    Purge,
}

/// A package as the user names it, e.g. `npm:typescript@5.4` or `brew:--cask firefox`.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct PackageRef {
    /// [`PackageManager::id`], e.g. `"npm"`, `"brew"`.
    pub manager: String,
    pub name: String,
    /// Exact version to install; `None` means latest.
    #[serde(default)]
    pub version: Option<String>,
    /// Homebrew cask instead of formula. Ignored by other managers.
    #[serde(default)]
    pub cask: bool,
}

/// A package installed through a manager.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct InstalledPackage {
    pub manager: String,
    pub name: String,
    pub version: Option<String>,
    /// Newest available version when known (filled from [`PackageManager::outdated`]).
    pub latest: Option<String>,
    /// On-disk size in bytes, 0 when unknown.
    pub size: u64,
    pub path: Option<PathBuf>,
    /// Homebrew cask (only casks can be purged). False for other managers.
    #[serde(default)]
    pub cask: bool,
}

/// An installed package with a newer version available.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Outdated {
    pub name: String,
    pub current: String,
    pub latest: String,
}

/// One search result.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SearchHit {
    pub name: String,
    pub version: Option<String>,
    pub description: Option<String>,
    /// Homebrew cask hit; install it with [`PackageRef::cask`] set. False elsewhere.
    #[serde(default)]
    pub cask: bool,
}

/// A requested operation. `id` is unique per request and keys streamed output and history.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Operation {
    pub id: String,
    pub op: OpKind,
    pub package: PackageRef,
}

/// One package manager (npm, brew, winget, ...). Register implementations in
/// `vixist_providers::managers()`.
pub trait PackageManager: Send + Sync {
    /// Stable short id used in [`PackageRef::manager`], e.g. `"npm"`, `"brew"`.
    fn id(&self) -> &'static str;

    /// Name shown in the UI, e.g. `"Homebrew"`.
    fn display_name(&self) -> &'static str;

    /// True when the manager's CLI is installed and usable on this machine.
    fn available(&self) -> bool;

    /// Whether this manager can perform `op` at all.
    fn supports(&self, op: OpKind) -> bool;

    /// Reject names and versions that are not valid for this manager. Must run before
    /// [`Self::command`]. Defaults to the shared validator in [`crate::validate`].
    fn validate(&self, pkg: &PackageRef) -> Result<()> {
        crate::validate::validate(pkg)
    }

    /// Exact command for `op` on `pkg`, for preview and for the job runner. Implementations
    /// call [`Self::validate`] first and return an error for unsupported operations or
    /// protected packages.
    fn command(&self, op: OpKind, pkg: &PackageRef) -> Result<CleanCommand>;

    /// True when `op` needs admin rights (Chocolatey); the runner then elevates through UAC.
    fn needs_elevation(&self, _op: OpKind) -> bool {
        false
    }

    /// Globally installed packages.
    fn list_installed(&self) -> Result<Vec<InstalledPackage>>;

    /// Installed packages with a newer version. Empty when the manager cannot tell.
    fn outdated(&self) -> Result<Vec<Outdated>> {
        Ok(Vec::new())
    }

    /// Packages matching `query`. Empty when the manager has no search.
    fn search(&self, _query: &str) -> Result<Vec<SearchHit>> {
        Ok(Vec::new())
    }

    /// Why `pkg` must not be uninstalled or purged, or `None` when removal is allowed.
    /// Defaults to the shared list in [`crate::validate::protected`].
    fn protected(&self, pkg: &PackageRef) -> Option<String> {
        crate::validate::protected(pkg)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn op_kind_is_snake_case() {
        assert_eq!(
            serde_json::to_value(OpKind::Uninstall).unwrap(),
            json!("uninstall")
        );
        let op: OpKind = serde_json::from_value(json!("purge")).unwrap();
        assert_eq!(op, OpKind::Purge);
    }

    #[test]
    fn package_ref_defaults_optional_fields() {
        let p: PackageRef =
            serde_json::from_value(json!({"manager": "npm", "name": "is-number"})).unwrap();
        assert_eq!(p.version, None);
        assert!(!p.cask);
    }

    #[test]
    fn operation_shape() {
        let op = Operation {
            id: "op-1".into(),
            op: OpKind::Install,
            package: PackageRef {
                manager: "brew".into(),
                name: "hello".into(),
                version: None,
                cask: false,
            },
        };
        let v = serde_json::to_value(&op).unwrap();
        assert_eq!(
            v,
            json!({"id": "op-1", "op": "install",
                   "package": {"manager": "brew", "name": "hello", "version": null, "cask": false}})
        );
        assert_eq!(serde_json::from_value::<Operation>(v).unwrap(), op);
    }

    #[test]
    fn listing_shapes() {
        let i = InstalledPackage {
            cask: false,
            manager: "npm".into(),
            name: "typescript".into(),
            version: Some("5.4.0".into()),
            latest: None,
            size: 10,
            path: Some(PathBuf::from("/x")),
        };
        assert_eq!(
            serde_json::to_value(&i).unwrap(),
            json!({"manager": "npm", "name": "typescript", "version": "5.4.0",
                   "latest": null, "size": 10, "path": "/x", "cask": false})
        );
        let o = Outdated {
            name: "a".into(),
            current: "1".into(),
            latest: "2".into(),
        };
        assert_eq!(
            serde_json::to_value(&o).unwrap(),
            json!({"name": "a", "current": "1", "latest": "2"})
        );
        let s = SearchHit {
            cask: false,
            name: "a".into(),
            version: None,
            description: Some("d".into()),
        };
        assert_eq!(
            serde_json::to_value(&s).unwrap(),
            json!({"name": "a", "version": null, "description": "d", "cask": false})
        );
    }

    struct Fake;
    impl PackageManager for Fake {
        fn id(&self) -> &'static str {
            "fake"
        }
        fn display_name(&self) -> &'static str {
            "Fake"
        }
        fn available(&self) -> bool {
            true
        }
        fn supports(&self, op: OpKind) -> bool {
            op != OpKind::Purge
        }
        fn command(&self, op: OpKind, pkg: &PackageRef) -> Result<CleanCommand> {
            self.validate(pkg)?;
            Ok(CleanCommand {
                program: "fake".into(),
                args: vec![format!("{op:?}").to_lowercase(), pkg.name.clone()],
            })
        }
        fn list_installed(&self) -> Result<Vec<InstalledPackage>> {
            Ok(Vec::new())
        }
    }

    #[test]
    fn trait_defaults() {
        let m: Box<dyn PackageManager> = Box::new(Fake);
        assert!(!m.needs_elevation(OpKind::Install));
        assert!(m.outdated().unwrap().is_empty());
        assert!(m.search("x").unwrap().is_empty());
        let pkg = PackageRef {
            manager: "fake".into(),
            name: "ok".into(),
            version: None,
            cask: false,
        };
        assert_eq!(
            m.command(OpKind::Install, &pkg).unwrap().args,
            ["install", "ok"]
        );
        let bad = PackageRef {
            name: "--prefix=/".into(),
            ..pkg
        };
        assert!(m.command(OpKind::Install, &bad).is_err());
    }
}
