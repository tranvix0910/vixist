//! Docker: images, volumes and build cache, read from `docker system df -v --format json`.
//!
//! Docker data lives inside the daemon (a VM on macOS and Windows), so artifact paths are
//! pseudo paths (`docker:image/<id>`) that do not exist on disk. Cleaning goes through
//! [`Provider::native_clean_command`]; volumes get no command because they hold user data.

use std::io::Read;
use std::path::PathBuf;
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

use serde_json::Value;
use vixist_core::{Artifact, ArtifactKind, CleanCommand, Provider, Result, Scope};

pub struct Docker;

const TIMEOUT: Duration = Duration::from_secs(20);

impl Provider for Docker {
    fn id(&self) -> &'static str {
        "docker"
    }

    fn display_name(&self) -> &'static str {
        "Docker"
    }

    /// Empty when docker is missing, the daemon is down or the call times out.
    fn list_global(&self) -> Result<Vec<Artifact>> {
        let out = run_with_timeout(
            vixist_core::job::no_window(&mut Command::new("docker"))
                .args(["system", "df", "-v", "--format", "json"]),
            TIMEOUT,
        );
        Ok(out.map(|s| parse_df(&s)).unwrap_or_default())
    }

    fn native_clean_command(&self, artifact: &Artifact) -> Option<CleanCommand> {
        let path = artifact.path.to_str()?;
        let args: Vec<&str> = if let Some(id) = path.strip_prefix("docker:image/") {
            // `rm <id>` refuses an image with several tags; removing every tag removes
            // the image without forcing past containers that use it.
            let mut args = vec!["image", "rm"];
            match artifact.name.contains(TAG_SEP) {
                true => args.extend(artifact.name.split(TAG_SEP)),
                false => args.push(id),
            }
            args
        } else if path == "docker:build-cache" {
            vec!["builder", "prune", "--force"]
        } else {
            return None;
        };
        Some(CleanCommand {
            program: "docker".into(),
            args: args.into_iter().map(String::from).collect(),
        })
    }
}

/// Joins the `repo:tag` refs of an image with several tags in [`Artifact::name`].
const TAG_SEP: &str = ", ";

/// Stdout of `cmd` if it exits successfully within `timeout`. Kills it otherwise.
fn run_with_timeout(cmd: &mut Command, timeout: Duration) -> Option<String> {
    let mut child = cmd
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .ok()?;
    let mut stdout = child.stdout.take()?;
    // Read on a thread so a full pipe cannot block the child while we poll.
    let reader = std::thread::spawn(move || {
        let mut s = String::new();
        stdout.read_to_string(&mut s).map(|_| s)
    });
    let start = Instant::now();
    let status = loop {
        match child.try_wait().ok()? {
            Some(status) => break status,
            None if start.elapsed() > timeout => {
                let _ = child.kill();
                let _ = child.wait();
                return None;
            }
            None => std::thread::sleep(Duration::from_millis(50)),
        }
    };
    let out = reader.join().ok()?.ok()?;
    status.success().then_some(out)
}

/// Artifacts from the `docker system df -v --format json` document.
fn parse_df(json: &str) -> Vec<Artifact> {
    let Ok(doc) = serde_json::from_str::<Value>(json) else {
        return Vec::new();
    };
    let list = |key: &str| doc[key].as_array().cloned().unwrap_or_default();
    let mut out: Vec<Artifact> = Vec::new();

    // `df` lists one row per tag; one artifact per image id, so paths stay unique.
    let mut seen: Vec<(String, Vec<String>)> = Vec::new();
    for img in list("Images") {
        let (Some(id), repo, tag) = (
            str_of(&img, "ID"),
            str_of(&img, "Repository"),
            str_of(&img, "Tag"),
        ) else {
            continue;
        };
        let short = id.trim_start_matches("sha256:").get(..12).unwrap_or(id);
        let name = match repo {
            Some(r) if r != "<none>" => r.to_string(),
            _ => short.to_string(),
        };
        let tag = tag.filter(|t| *t != "<none>");
        // Only `repo:tag` pairs are refs `docker image rm` accepts; `<none>` rows are not.
        let reference = repo
            .filter(|r| *r != "<none>")
            .zip(tag)
            .map(|(r, t)| format!("{r}:{t}"));
        if let Some(i) = seen.iter().position(|(s, _)| s == id) {
            seen[i].1.extend(reference);
            if seen[i].1.len() > 1 {
                out[i].name = seen[i].1.join(TAG_SEP);
                out[i].version = None;
            }
            continue;
        }
        seen.push((id.to_string(), reference.into_iter().collect()));
        // UniqueSize is what removing the image frees; layers shared with others stay.
        let size = str_of(&img, "UniqueSize")
            .or(str_of(&img, "Size"))
            .map_or(0, parse_size);
        out.push(artifact(
            name,
            tag.map(String::from),
            format!("docker:image/{id}"),
            ArtifactKind::Package,
            Scope::Global,
            size,
        ));
    }

    for vol in list("Volumes") {
        let Some(name) = str_of(&vol, "Name") else {
            continue;
        };
        let size = str_of(&vol, "Size").map_or(0, parse_size);
        out.push(artifact(
            name.to_string(),
            None,
            format!("docker:volume/{name}"),
            ArtifactKind::Other,
            Scope::Global,
            size,
        ));
    }

    let cache = list("BuildCache");
    if !cache.is_empty() {
        let size = cache
            .iter()
            .filter_map(|c| str_of(c, "Size"))
            .map(parse_size)
            .sum();
        out.push(artifact(
            "build cache".into(),
            None,
            "docker:build-cache".into(),
            ArtifactKind::Cache,
            Scope::Cache,
            size,
        ));
    }
    out
}

fn str_of<'a>(v: &'a Value, key: &str) -> Option<&'a str> {
    v[key].as_str().filter(|s| !s.is_empty())
}

fn artifact(
    name: String,
    version: Option<String>,
    path: String,
    kind: ArtifactKind,
    scope: Scope,
    size: u64,
) -> Artifact {
    Artifact {
        provider: "docker".into(),
        name,
        version,
        path: PathBuf::from(path),
        scope,
        kind,
        size,
        last_used: None,
        stale: false,
        safety: Default::default(),
        safety_reason: String::new(),
    }
}

/// Docker's human sizes ("161.6MB", "90.11kB", "0B") use decimal units.
fn parse_size(s: &str) -> u64 {
    let s = s.trim();
    let split = s
        .find(|c: char| !(c.is_ascii_digit() || c == '.'))
        .unwrap_or(s.len());
    let (num, unit) = s.split_at(split);
    let Ok(n) = num.parse::<f64>() else {
        return 0;
    };
    let mult = match unit.trim().to_ascii_uppercase().as_str() {
        "" | "B" => 1e0,
        "KB" => 1e3,
        "MB" => 1e6,
        "GB" => 1e9,
        "TB" => 1e12,
        "PB" => 1e15,
        _ => return 0,
    };
    (n * mult) as u64
}

#[cfg(test)]
mod tests {
    use super::*;

    const DF: &str = r#"{
      "Images":[
        {"ID":"sha256:6252fe38f2a89eadab04b6b59c99285d3bf74cd89fa0103a660b656fe366ab9a","Repository":"postgres","Tag":"17-alpine","Size":"300MB","UniqueSize":"299.8MB"},
        {"ID":"sha256:abcdef0123456789","Repository":"<none>","Tag":"<none>","Size":"1GB","UniqueSize":""}
      ],
      "Containers":[{"ID":"c1","Size":"24.6kB"}],
      "Volumes":[{"Name":"pgdata","Size":"6.357GB","Mountpoint":"/var/lib/docker/volumes/pgdata/_data"}],
      "BuildCache":[{"ID":"a","Size":"1.5kB"},{"ID":"b","Size":"2MB"}]
    }"#;

    #[test]
    fn parses_df_document() {
        let a = parse_df(DF);
        assert_eq!(a.len(), 4);
        assert_eq!(a[0].name, "postgres");
        assert_eq!(a[0].version.as_deref(), Some("17-alpine"));
        assert_eq!(a[0].size, 299_800_000);
        assert_eq!(a[1].name, "abcdef012345");
        assert_eq!(a[1].version, None);
        assert_eq!(a[1].size, 1_000_000_000);
        assert_eq!(a[2].name, "pgdata");
        assert_eq!(a[2].path, PathBuf::from("docker:volume/pgdata"));
        assert_eq!(a[3].scope, Scope::Cache);
        assert_eq!(a[3].size, 2_001_500);
    }

    #[test]
    fn one_artifact_per_image_id() {
        let df = r#"{"Images":[
          {"ID":"sha256:1","Repository":"a","Tag":"t1","Size":"1MB"},
          {"ID":"sha256:1","Repository":"b","Tag":"t2","Size":"1MB"},
          {"ID":"sha256:1","Repository":"<none>","Tag":"<none>","Size":"1MB"},
          {"ID":"sha256:2","Repository":"c","Tag":"x","Size":"1MB"}
        ]}"#;
        let a = parse_df(df);
        assert_eq!(a.len(), 2);
        assert_eq!(a[0].name, "a:t1, b:t2");
        assert_eq!(a[0].size, 1_000_000);
        let args = Docker.native_clean_command(&a[0]).unwrap().args;
        assert_eq!(args, ["image", "rm", "a:t1", "b:t2"]);
        let args = Docker.native_clean_command(&a[1]).unwrap().args;
        assert_eq!(args, ["image", "rm", "sha256:2"]);
    }

    #[test]
    fn bad_output_is_empty() {
        assert!(parse_df("").is_empty());
        assert!(parse_df("Cannot connect to the Docker daemon").is_empty());
    }

    #[test]
    fn sizes() {
        assert_eq!(parse_size("0B"), 0);
        assert_eq!(parse_size("90.11kB"), 90_110);
        assert_eq!(parse_size("2GB"), 2_000_000_000);
        assert_eq!(parse_size("junk"), 0);
    }

    #[test]
    fn clean_commands_never_touch_volumes() {
        let a = parse_df(DF);
        let cmd = |i: usize| Docker.native_clean_command(&a[i]).map(|c| c.args.join(" "));
        assert_eq!(
            cmd(0).unwrap(),
            "image rm sha256:6252fe38f2a89eadab04b6b59c99285d3bf74cd89fa0103a660b656fe366ab9a"
        );
        assert_eq!(cmd(2), None);
        assert_eq!(cmd(3).unwrap(), "builder prune --force");
    }

    #[test]
    fn missing_program_is_none() {
        let out = run_with_timeout(
            &mut Command::new("vixist-surely-missing-binary"),
            Duration::from_secs(1),
        );
        assert!(out.is_none());
    }
}
