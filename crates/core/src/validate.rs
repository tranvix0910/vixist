//! Package name validation and protected packages (#42).
//!
//! Every [`PackageRef`] must pass [`validate`] before a command is built from it. Each
//! manager has its own name grammar; unknown managers get the strict baseline. All rules
//! are fail-closed: when in doubt, reject. None of them allow a leading `-` (option
//! injection), whitespace, quotes or shell metacharacters.

use std::io::Read;
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

use crate::{Error, PackageRef, Result};

/// Check `pkg.name` (and `pkg.version` when set) for `pkg.manager`.
pub fn validate(pkg: &PackageRef) -> Result<()> {
    validate_name(&pkg.manager, &pkg.name)?;
    match &pkg.version {
        Some(v) => validate_version(v),
        None => Ok(()),
    }
}

/// Check one package name for `manager`.
pub fn validate_name(manager: &str, name: &str) -> Result<()> {
    let ok = name.len() <= 214
        && !name.starts_with('-')
        && match manager {
            // npm, pnpm, yarn, bun share the npm registry grammar:
            // ^(@[a-z0-9-~][a-z0-9-._~]*/)?[a-z0-9-~][a-z0-9-._~]*$
            "npm" | "pnpm" | "yarn" | "bun" => {
                let npm = |s: &str| word(s, npm_first, |c| npm_first(c) || "._".contains(c));
                match name.strip_prefix('@') {
                    Some(scoped) => scoped
                        .split_once('/')
                        .is_some_and(|(scope, pkg)| npm(scope) && npm(pkg)),
                    None => npm(name),
                }
            }
            // `name`, `name@version` or `user/tap/name`.
            "brew" | "homebrew" => {
                let parts: Vec<&str> = name.split('/').collect();
                let formula = parts.last().is_some_and(|f| {
                    word(f, lower_alnum, |c| lower_alnum(c) || "@._+-".contains(c))
                });
                let tap = |s: &&str| word(s, alnum, |c| alnum(c) || "_-".contains(c));
                formula && matches!(parts.len(), 1 | 3) && parts[..parts.len() - 1].iter().all(tap)
            }
            "choco" | "chocolatey" => word(name, alnum, |c| alnum(c) || "._-".contains(c)),
            // Publisher.Name, at least one dot, no empty segments.
            "winget" => {
                name.contains('.')
                    && name
                        .split('.')
                        .all(|s| word(s, alnum, |c| alnum(c) || "_+-".contains(c)))
            }
            // `app` or `bucket/app`.
            "scoop" => {
                let part = |s: &str| word(s, alnum, |c| alnum(c) || "._-".contains(c));
                match name.split_once('/') {
                    Some((bucket, app)) => part(bucket) && part(app),
                    None => part(name),
                }
            }
            "cargo" => {
                name.len() <= 64
                    && word(name, |c| c.is_ascii_alphabetic(), |c| alnum(c) || "_-".contains(c))
            }
            // PyPI (PEP 508): starts and ends with a letter or digit.
            "uv" | "pipx" | "pip" | "python" => {
                name.ends_with(alnum) && word(name, alnum, |c| alnum(c) || "._-".contains(c))
            }
            _ => word(name, alnum, |c| alnum(c) || "@/._+~-".contains(c)),
        }
        // No path traversal in any grammar (`a/../b`, `..`).
        && !name.contains("..")
        && !local_file(manager, name);
    ok.then_some(()).ok_or_else(|| invalid(name, manager))
}

/// True when `manager` would read `name` as a file in its working directory instead of a
/// registry package (`npm i -g x.tgz`, `uv tool install x.whl`, `brew install x.rb`).
fn local_file(manager: &str, name: &str) -> bool {
    let suffixes: &[&str] = match manager {
        "npm" | "pnpm" | "yarn" | "bun" => &[".tgz", ".tar", ".tar.gz"],
        "uv" | "pipx" | "pip" | "python" => &[".whl", ".tar.gz", ".zip"],
        "choco" | "chocolatey" => &[".nupkg", ".nuspec"],
        "brew" | "homebrew" => &[".rb", ".json"],
        "scoop" => &[".json"],
        _ => &[],
    };
    let lower = name.to_ascii_lowercase();
    suffixes.iter().any(|s| lower.ends_with(s))
}

/// Check a free-text search query (`React`, `is number`, `@ang`). Search goes to an HTTP API
/// or a local index; managers that pass the query to their CLI (choco, winget, scoop) also
/// check it with [`validate_name`] inside `search`.
pub fn validate_query(query: &str) -> Result<()> {
    let q = query.trim();
    let ok =
        !q.is_empty() && q.len() <= 214 && !q.starts_with('-') && !q.chars().any(char::is_control);
    ok.then_some(()).ok_or_else(|| Error::InvalidPackage {
        name: query.to_string(),
        reason: "not a valid search query".into(),
    })
}

/// Check a version string such as `5.4.0`, `^1.2` or `1.0.0-rc.1+build`.
pub fn validate_version(version: &str) -> Result<()> {
    let ok = version.len() <= 64
        && word(
            version,
            |c| alnum(c) || "^~=".contains(c),
            |c| alnum(c) || "._+~^*=-".contains(c),
        );
    ok.then_some(()).ok_or_else(|| Error::InvalidPackage {
        name: version.to_string(),
        reason: "not a valid version".into(),
    })
}

/// Why `pkg` must not be removed (the manager itself, npm, corepack, ...), or `None`.
///
/// Homebrew formulae other installed formulae depend on are checked separately with
/// [`brew_dependents`], because that needs to run `brew`.
pub fn protected(pkg: &PackageRef) -> Option<String> {
    let name = pkg.name.to_ascii_lowercase();
    let core = matches!(
        (pkg.manager.as_str(), name.as_str()),
        ("npm", "npm" | "corepack")
            | ("pnpm", "pnpm")
            | ("yarn", "yarn")
            | ("bun", "bun")
            | ("brew" | "homebrew", "brew")
            | ("choco" | "chocolatey", "chocolatey")
            | ("scoop", "scoop")
            | ("winget", "microsoft.appinstaller")
            | ("uv", "uv")
            | ("pipx", "pipx")
    );
    core.then(|| format!("{} is needed by {} itself", pkg.name, pkg.manager))
}

/// Installed Homebrew formulae that depend on `name`, from `<brew> uses --installed <name>`.
/// Non-empty means uninstalling `name` would break them. `brew` is the program to run
/// (normally `"brew"`); the call is killed after `timeout`.
pub fn brew_dependents(brew: &str, name: &str, timeout: Duration) -> Result<Vec<String>> {
    validate_name("brew", name)?;
    let fail = |message: String| Error::Provider {
        provider: "brew".into(),
        message,
    };
    let mut child = crate::job::no_window(&mut Command::new(brew))
        .args(["uses", "--installed", name])
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .map_err(|e| fail(format!("{brew}: {e}")))?;
    let mut stdout = child.stdout.take().expect("piped stdout");
    let reader = std::thread::spawn(move || {
        let mut out = String::new();
        let _ = stdout.read_to_string(&mut out);
        out
    });
    let start = Instant::now();
    let status = loop {
        match child.try_wait()? {
            Some(status) => break status,
            None if start.elapsed() >= timeout => {
                let _ = child.kill();
                let _ = child.wait();
                return Err(fail(format!(
                    "brew uses timed out after {}s",
                    timeout.as_secs()
                )));
            }
            None => std::thread::sleep(Duration::from_millis(20)),
        }
    };
    let out = reader.join().unwrap_or_default();
    if !status.success() {
        return Err(fail(format!("brew uses exited with {status}")));
    }
    Ok(out.split_whitespace().map(str::to_string).collect())
}

/// Non-empty, first char passes `first`, every other char passes `rest`.
fn word(s: &str, first: impl Fn(char) -> bool, rest: impl Fn(char) -> bool) -> bool {
    let mut chars = s.chars();
    chars.next().is_some_and(first) && chars.all(rest)
}

fn alnum(c: char) -> bool {
    c.is_ascii_alphanumeric()
}

fn lower_alnum(c: char) -> bool {
    c.is_ascii_lowercase() || c.is_ascii_digit()
}

fn npm_first(c: char) -> bool {
    lower_alnum(c) || "-~".contains(c)
}

fn invalid(name: &str, manager: &str) -> Error {
    Error::InvalidPackage {
        name: name.to_string(),
        reason: format!("not a valid {manager} package name"),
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

    const MANAGERS: [&str; 10] = [
        "npm", "pnpm", "brew", "choco", "winget", "scoop", "cargo", "uv", "pipx", "other",
    ];

    #[test]
    fn accepts_normal_names() {
        let ok = [
            ("npm", "is-number"),
            ("npm", "@types/node"),
            ("npm", "lodash.merge"),
            ("pnpm", "@scope/a_b"),
            ("brew", "hello"),
            ("brew", "python@3.12"),
            ("brew", "gtk+3"),
            ("brew", "homebrew/cask/firefox"),
            ("brew", "hashicorp/tap/terraform"),
            ("choco", "nodejs.install"),
            ("choco", "7zip"),
            ("winget", "Microsoft.PowerToys"),
            ("winget", "Git.Git"),
            ("winget", "Microsoft.VisualStudio.2022.Community"),
            ("scoop", "git"),
            ("scoop", "extras/vscode"),
            ("cargo", "ripgrep"),
            ("cargo", "cargo-edit"),
            ("uv", "ruff"),
            ("pipx", "Django"),
            ("pipx", "zope.interface"),
            ("other", "g++"),
        ];
        for (m, n) in ok {
            assert!(validate(&pkg(m, n)).is_ok(), "{m}:{n}");
        }
    }

    #[test]
    fn rejects_injection_for_every_manager() {
        let bad = [
            "",
            "-g",
            "--prefix=/",
            "--force",
            "a b",
            "a\tb",
            "a\nb",
            "a;rm -rf /",
            "x; rm -rf ~",
            "a'b",
            "a\"b",
            "$(x)",
            "${HOME}",
            "`id`",
            "a|b",
            "a&b",
            "a&&b",
            "a>b",
            "a\\b",
            "../etc",
            "a/../../b",
            "/abs/path",
            "C:\\Windows",
            "ä",
        ];
        for m in MANAGERS {
            for n in bad {
                assert!(validate(&pkg(m, n)).is_err(), "{m}:{n:?}");
            }
        }
    }

    #[test]
    fn rejects_per_manager_shapes() {
        let bad = [
            ("npm", "UpperCase"),
            ("npm", ".hidden"),
            ("npm", "_private"),
            ("npm", "@scope"),
            ("npm", "@scope/"),
            ("npm", "a/b"),
            ("brew", "Hello"),
            ("brew", "user/name"),
            ("brew", "a/b/c/d"),
            ("brew", "@foo"),
            ("winget", "NoDot"),
            ("winget", "Pub..Name"),
            ("winget", "Pub.Name."),
            ("winget", "Pub/Name"),
            ("scoop", "a/b/c"),
            ("scoop", "/app"),
            ("cargo", "1crate"),
            ("cargo", "a.b"),
            ("cargo", "a@1"),
            ("uv", "name-"),
            ("uv", "pkg[extra]"),
            ("uv", "pkg==1.0"),
            ("choco", "a/b"),
            // Read as local files by the manager, not registry names.
            ("npm", "evil.tgz"),
            ("pnpm", "evil.tgz"),
            ("yarn", "foo.tar"),
            ("bun", "a.tar.gz"),
            ("uv", "evil-1.0-py3-none-any.whl"),
            ("pipx", "evil-1.0-py3-none-any.whl"),
            ("pipx", "evil-1.0.tar.gz"),
            ("uv", "evil.zip"),
            ("choco", "evil.nupkg"),
            ("brew", "evil.rb"),
            ("scoop", "evil.json"),
        ];
        for (m, n) in bad {
            assert!(validate(&pkg(m, n)).is_err(), "{m}:{n}");
        }
    }

    #[test]
    fn search_queries_are_free_text_without_options() {
        for q in ["React", "is number", "@ang", "@angular/", "Git"] {
            assert!(validate_query(q).is_ok(), "{q}");
        }
        for q in ["", "  ", "-g", "--force", "a\nb", "a\u{0}"] {
            assert!(validate_query(q).is_err(), "{q:?}");
        }
    }

    #[test]
    fn validates_versions() {
        for v in [
            "5.4.0",
            "^1.2",
            "~1.2.3",
            "1.0.0-rc.1+build.5",
            "latest",
            "3.*",
        ] {
            assert!(validate_version(v).is_ok(), "{v}");
        }
        for v in [
            "", "--force", "-1", "1 2", "1;id", "$(id)", "1|x", "1/2", "1'",
        ] {
            assert!(validate_version(v).is_err(), "{v:?}");
        }
        let mut p = pkg("npm", "ok");
        p.version = Some("--force".into());
        assert!(validate(&p).is_err());
    }

    #[test]
    fn protects_the_managers_themselves() {
        for (m, n) in [
            ("npm", "npm"),
            ("npm", "corepack"),
            ("pnpm", "pnpm"),
            ("brew", "brew"),
            ("choco", "chocolatey"),
            ("chocolatey", "Chocolatey"),
            ("scoop", "scoop"),
            ("winget", "Microsoft.AppInstaller"),
        ] {
            assert!(protected(&pkg(m, n)).is_some(), "{m}:{n}");
        }
        assert!(protected(&pkg("npm", "is-number")).is_none());
        assert!(protected(&pkg("brew", "hello")).is_none());
    }

    #[test]
    fn brew_dependents_validates_before_running() {
        // The program does not exist: a validation error proves nothing was spawned.
        let err = brew_dependents("vixist-no-brew", "--force", Duration::from_secs(1));
        assert!(matches!(err, Err(Error::InvalidPackage { .. })));
    }

    #[cfg(unix)]
    #[test]
    fn brew_dependents_parses_and_times_out() {
        use std::os::unix::fs::PermissionsExt;
        let dir = tempfile::tempdir().unwrap();
        let fake = |body: &str| {
            let p = dir.path().join(format!("brew{}", body.len()));
            std::fs::write(&p, format!("#!/bin/sh\n{body}\n")).unwrap();
            std::fs::set_permissions(&p, std::fs::Permissions::from_mode(0o755)).unwrap();
            p.to_string_lossy().into_owned()
        };
        let t = Duration::from_secs(5);
        // Echoes its args so the test sees exactly what was passed.
        let echo =
            fake(r#"[ "$1 $2 $3" = "uses --installed openssl@3" ] && printf 'curl\nwget\n'"#);
        assert_eq!(
            brew_dependents(&echo, "openssl@3", t).unwrap(),
            ["curl", "wget"]
        );
        assert!(brew_dependents(&echo, "hello", t).is_err()); // exit 1
        let none = fake("exit 0");
        assert!(brew_dependents(&none, "hello", t).unwrap().is_empty());
        let slow = fake("exec sleep 30");
        let start = Instant::now();
        assert!(brew_dependents(&slow, "hello", Duration::from_millis(200)).is_err());
        assert!(start.elapsed() < Duration::from_secs(5));
    }
}
