//! Leftover app data after an uninstall (#52).
//!
//! Finds likely leftovers by exact name or exact bundle id (ASCII case-insensitive, like
//! APFS and NTFS) in the standard per-user locations: `~/Library/...` on macOS,
//! `%APPDATA%` and `%LOCALAPPDATA%` on Windows. Never fuzzy: `firefox` does not match
//! `firefox-dev` or `Firefox Nightly`. Candidates are only shown; the user ticks each one
//! and [`clean`] moves them to the Trash through the clean engine, never permanently.

use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use crate::clean::{self, CleanOpts, CleanReport};
use crate::{Artifact, ArtifactKind, Scope};

/// One possible leftover path and why it matched.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Leftover {
    pub path: PathBuf,
    /// Human readable reason, e.g. `"Application Support folder named firefox"`.
    pub reason: String,
    pub size: u64,
}

/// What an entry in a location must be called to match.
#[derive(Clone, Copy)]
// Bundle ids exist on macOS only.
#[cfg_attr(not(target_os = "macos"), allow(dead_code))]
enum Key {
    Name,
    BundleId,
    /// `<bundle id><suffix>`, e.g. `.plist`.
    BundleIdWith(&'static str),
}

/// (dir relative to home, label, key).
#[cfg(target_os = "macos")]
const LOCATIONS: &[(&str, &str, Key)] = &[
    (
        "Library/Application Support",
        "Application Support",
        Key::Name,
    ),
    (
        "Library/Application Support",
        "Application Support",
        Key::BundleId,
    ),
    ("Library/Caches", "Caches", Key::Name),
    ("Library/Caches", "Caches", Key::BundleId),
    ("Library/Logs", "Logs", Key::Name),
    ("Library/Containers", "Containers", Key::BundleId),
    ("Library/HTTPStorages", "HTTPStorages", Key::BundleId),
    ("Library/WebKit", "WebKit", Key::BundleId),
    (
        "Library/Preferences",
        "Preferences",
        Key::BundleIdWith(".plist"),
    ),
    (
        "Library/Saved Application State",
        "Saved Application State",
        Key::BundleIdWith(".savedState"),
    ),
];

// shortcut: uses <home>\AppData\{Roaming,Local}, ignores a relocated %APPDATA%; read the env vars if users report it.
#[cfg(windows)]
const LOCATIONS: &[(&str, &str, Key)] = &[
    ("AppData/Roaming", "%APPDATA%", Key::Name),
    ("AppData/Local", "%LOCALAPPDATA%", Key::Name),
];

#[cfg(not(any(target_os = "macos", windows)))]
const LOCATIONS: &[(&str, &str, Key)] = &[];

/// Leftover candidates for package `name` (and its macOS `bundle_id` when known),
/// searched under the user's home `home`. Names that could escape a location
/// (separators, `..`) and malformed bundle ids find nothing.
pub fn find(home: &Path, name: &str, bundle_id: Option<&str>) -> Vec<Leftover> {
    let name = Some(name).filter(|n| plain(n) && !shared(n));
    let bundle_id = bundle_id.filter(|b| {
        plain(b)
            && b.contains('.')
            && b.chars()
                .all(|c| c.is_ascii_alphanumeric() || ".-_".contains(c))
    });
    let mut out: Vec<Leftover> = Vec::new();
    for &(rel, label, key) in LOCATIONS {
        let (want, reason) = match (key, name, bundle_id) {
            (Key::Name, Some(n), _) => (n.to_string(), format!("{label} folder named {n}")),
            (Key::BundleId, _, Some(b)) => (b.to_string(), format!("{label} entry for {b}")),
            (Key::BundleIdWith(ext), _, Some(b)) => {
                (format!("{b}{ext}"), format!("{label} file for {b}"))
            }
            _ => continue,
        };
        let dir = home.join(rel);
        let Ok(entries) = std::fs::read_dir(&dir) else {
            continue;
        };
        for e in entries.flatten() {
            let path = e.path();
            if e.file_name()
                .to_str()
                .is_some_and(|f| f.eq_ignore_ascii_case(&want))
                && !out.iter().any(|l| l.path == path)
            {
                let size = crate::size::dir_size(&path).bytes;
                out.push(Leftover {
                    path,
                    reason: reason.clone(),
                    size,
                });
            }
        }
    }
    out
}

/// Move the leftovers the user ticked to the Trash / Recycle Bin (never permanent).
/// Goes through [`clean::plan`] and [`clean::execute`], so protected paths and paths
/// behind links are refused.
pub fn clean(items: &[Leftover], dry_run: bool) -> CleanReport {
    let artifacts: Vec<Artifact> = items
        .iter()
        .map(|l| Artifact {
            provider: "leftovers".into(),
            name: l
                .path
                .file_name()
                .map(|n| n.to_string_lossy().into_owned())
                .unwrap_or_default(),
            version: None,
            path: l.path.clone(),
            scope: Scope::Cache,
            kind: ArtifactKind::Other,
            size: l.size,
            last_used: None,
            stale: false,
            safety: Default::default(),
            safety_reason: String::new(),
        })
        .collect();
    let opts = CleanOpts {
        dry_run,
        permanent: false,
    };
    let plan = clean::plan(&artifacts, &opts);
    let mut report = clean::execute(&plan, &[]);
    report.failed.extend(plan.refused);
    report
}

/// Folder names that tools and vendors share across many packages (`~/Library/Caches/pip`,
/// `Application Support/Google`): never leftovers of one uninstalled package.
fn shared(name: &str) -> bool {
    const SHARED: &[&str] = &[
        "pip",
        "pipx",
        "uv",
        "npm",
        "node",
        "node-gyp",
        "pnpm",
        "yarn",
        "bun",
        "electron",
        "electron-builder",
        "cargo",
        "rustup",
        "go",
        "go-build",
        "gradle",
        "maven",
        "deno",
        "typescript",
        "homebrew",
        "cocoapods",
        "google",
        "microsoft",
        "apple",
        "mozilla",
        "jetbrains",
        "python",
        "java",
        "ms-playwright",
        "puppeteer",
        "nuget",
        "packages",
        "temp",
        "crashdumps",
    ];
    SHARED.iter().any(|s| s.eq_ignore_ascii_case(name))
}

/// One path component, not `.` or `..`.
fn plain(s: &str) -> bool {
    !s.is_empty() && s != "." && s != ".." && !s.contains(['/', '\\', ':', '\0'])
}

#[cfg(test)]
mod tests {
    use super::*;

    fn touch(home: &Path, rel: &str) {
        let p = home.join(rel);
        std::fs::create_dir_all(p.parent().unwrap()).unwrap();
        if rel.ends_with('/') {
            std::fs::create_dir_all(&p).unwrap();
        } else {
            std::fs::write(&p, b"x").unwrap();
        }
    }

    fn names(found: &[Leftover], home: &Path) -> Vec<String> {
        let mut v: Vec<String> = found
            .iter()
            .map(|l| {
                l.path
                    .strip_prefix(home)
                    .unwrap()
                    .to_string_lossy()
                    .replace('\\', "/")
            })
            .collect();
        v.sort();
        v
    }

    /// Unrelated look-alikes in every location; none may match `firefox` / `org.mozilla.firefox`.
    fn decoys(home: &Path) {
        for (rel, _, _) in LOCATIONS {
            for n in [
                "firefox-dev/",
                "Firefox Nightly/",
                "firefox.old/",
                "myfirefox/",
                "org.mozilla.firefox.beta/",
                "org.mozilla.firefoxx.plist",
                "org.mozilla.firefox.plist.bak",
                "org.mozilla/",
            ] {
                touch(home, &format!("{rel}/{n}"));
            }
        }
    }

    #[test]
    fn shared_tool_folders_are_never_leftovers() {
        let tmp = tempfile::tempdir().unwrap();
        let h = tmp.path();
        for d in ["pip", "Yarn", "electron", "Google"] {
            touch(h, &format!("Library/Caches/{d}/"));
            touch(h, &format!("Library/Application Support/{d}/"));
            touch(h, &format!("AppData/Roaming/{d}/"));
            touch(h, &format!("AppData/Local/{d}/"));
        }
        for n in ["pip", "yarn", "electron", "google"] {
            assert!(find(h, n, None).is_empty(), "{n}");
        }
    }

    #[cfg(target_os = "macos")]
    #[test]
    fn finds_exact_matches_on_macos() {
        let home = tempfile::tempdir().unwrap();
        let h = home.path();
        decoys(h);
        touch(h, "Library/Application Support/Firefox/profiles.ini");
        touch(h, "Library/Caches/org.mozilla.firefox/");
        touch(h, "Library/Preferences/org.mozilla.firefox.plist");
        touch(
            h,
            "Library/Saved Application State/org.mozilla.firefox.savedState/",
        );
        let found = find(h, "firefox", Some("org.mozilla.firefox"));
        assert_eq!(
            names(&found, h),
            [
                "Library/Application Support/Firefox",
                "Library/Caches/org.mozilla.firefox",
                "Library/Preferences/org.mozilla.firefox.plist",
                "Library/Saved Application State/org.mozilla.firefox.savedState",
            ]
        );
        let pref = found
            .iter()
            .find(|l| l.path.ends_with("org.mozilla.firefox.plist"))
            .unwrap();
        assert_eq!(pref.reason, "Preferences file for org.mozilla.firefox");
        assert!(found.iter().all(|l| l.size > 0 || l.path.is_dir()));
    }

    #[cfg(windows)]
    #[test]
    fn finds_exact_matches_on_windows() {
        let home = tempfile::tempdir().unwrap();
        let h = home.path();
        decoys(h);
        touch(h, "AppData/Roaming/Firefox/x");
        touch(h, "AppData/Local/firefox/");
        let found = find(h, "firefox", Some("org.mozilla.firefox"));
        assert_eq!(
            names(&found, h),
            ["AppData/Local/firefox", "AppData/Roaming/Firefox"]
        );
        assert!(found
            .iter()
            .any(|l| l.reason == "%APPDATA% folder named firefox"));
    }

    #[test]
    fn unrelated_names_find_nothing() {
        let home = tempfile::tempdir().unwrap();
        let h = home.path();
        decoys(h);
        assert!(find(h, "firefox", Some("org.mozilla.firefox")).is_empty());
        assert!(find(h, "fire", None).is_empty());
    }

    #[test]
    fn rejects_names_that_escape_a_location() {
        let home = tempfile::tempdir().unwrap();
        let h = home.path();
        for (rel, _, _) in LOCATIONS {
            touch(h, &format!("{rel}/x/"));
        }
        for bad in ["", ".", "..", "../x", "a/b", "a\\b"] {
            assert!(find(h, bad, Some(bad)).is_empty(), "{bad:?}");
        }
        // A bundle id needs a dot: `x` exists everywhere but must not match as one.
        assert!(find(h, "unrelated", Some("x")).is_empty());
    }

    #[test]
    fn clean_moves_to_trash_only() {
        let dir = tempfile::tempdir().unwrap();
        let item = Leftover {
            path: dir.path().join("Firefox"),
            reason: "test".into(),
            size: 1,
        };
        std::fs::create_dir(&item.path).unwrap();
        // Dry run touches nothing; protected paths are refused by the clean engine.
        let home = Leftover {
            path: dirs::home_dir().unwrap(),
            reason: "test".into(),
            size: 0,
        };
        let report = clean(&[item.clone(), home], true);
        assert!(report.dry_run);
        assert_eq!(report.cleaned, std::slice::from_ref(&item.path));
        assert_eq!(report.failed.len(), 1);
        assert!(item.path.exists());
    }
}
