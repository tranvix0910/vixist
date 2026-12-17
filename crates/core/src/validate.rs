//! Package name validation and protected packages (#42).
//!
//! Every [`PackageRef`] must pass [`validate`] before a command is built from it.
//! The current body is a strict baseline shared by all managers; #42 replaces it with
//! per-manager rules. It must stay fail-closed: when in doubt, reject.

use crate::{Error, PackageRef, Result};

/// Check `pkg.name` (and `pkg.version` when set) for `pkg.manager`.
///
/// Rejects empty values, a leading `-` (option injection), and any character outside
/// `[A-Za-z0-9@/._+~-]` (spaces, quotes, `;`, `$`, `|`, ...).
pub fn validate(pkg: &PackageRef) -> Result<()> {
    validate_name(&pkg.manager, &pkg.name)?;
    match &pkg.version {
        Some(v) => validate_version(v),
        None => Ok(()),
    }
}

/// Check one package name for `manager`.
pub fn validate_name(manager: &str, name: &str) -> Result<()> {
    let _ = manager; // per-manager rules arrive in #42
    check(name, "package name")
}

/// Check a version string such as `5.4.0` or `^1.2`.
pub fn validate_version(version: &str) -> Result<()> {
    check(version, "version")
}

/// Why `pkg` must not be removed (the manager itself, npm, corepack, ...), or `None`.
pub fn protected(pkg: &PackageRef) -> Option<String> {
    let core = matches!(
        (pkg.manager.as_str(), pkg.name.as_str()),
        ("npm", "npm" | "corepack") | ("pnpm", "pnpm") | ("yarn", "yarn") | ("bun", "bun")
    );
    core.then(|| format!("{} is needed by {} itself", pkg.name, pkg.manager))
}

fn check(value: &str, what: &str) -> Result<()> {
    let ok = !value.is_empty()
        && !value.starts_with('-')
        && value
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || "@/._+~-".contains(c));
    if ok {
        Ok(())
    } else {
        Err(Error::InvalidPackage {
            name: value.to_string(),
            reason: format!("not a valid {what}"),
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn pkg(manager: &str, name: &str) -> PackageRef {
        PackageRef {
            manager: manager.into(),
            name: name.into(),
            version: None,
            cask: false,
        }
    }

    #[test]
    fn accepts_normal_names() {
        for n in [
            "is-number",
            "@types/node",
            "hello",
            "Microsoft.PowerToys",
            "g++",
        ] {
            assert!(validate(&pkg("npm", n)).is_ok(), "{n}");
        }
    }

    #[test]
    fn rejects_injection() {
        for n in [
            "",
            "-g",
            "--prefix=/",
            "a b",
            "a;rm -rf /",
            "a'b",
            "a\"b",
            "$(x)",
            "a|b",
        ] {
            assert!(validate(&pkg("npm", n)).is_err(), "{n}");
        }
        let mut p = pkg("npm", "ok");
        p.version = Some("--force".into());
        assert!(validate(&p).is_err());
    }

    #[test]
    fn protects_the_manager_itself() {
        assert!(protected(&pkg("npm", "npm")).is_some());
        assert!(protected(&pkg("npm", "corepack")).is_some());
        assert!(protected(&pkg("npm", "is-number")).is_none());
    }
}
