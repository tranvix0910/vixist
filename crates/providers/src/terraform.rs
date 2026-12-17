//! Terraform: .terraform dirs and the plugin cache.

use std::path::{Path, PathBuf};

use vixist_core::size::dir_size;
use vixist_core::{Artifact, ArtifactKind, DirEntryInfo, ProjectHit, Provider, Result, Scope};

use crate::util::{env_path, has_dir, home_join};

pub struct Terraform;

impl Provider for Terraform {
    fn id(&self) -> &'static str {
        "terraform"
    }

    fn display_name(&self) -> &'static str {
        "Terraform"
    }

    fn global_locations(&self) -> Vec<PathBuf> {
        plugin_cache_dir().into_iter().collect()
    }

    fn list_global(&self) -> Result<Vec<Artifact>> {
        Ok(plugin_cache_dir()
            .map(|d| list_plugin_cache(&d))
            .unwrap_or_default())
    }

    /// Reports `.terraform/providers` and `.terraform/modules` separately, not the whole
    /// `.terraform`: both are re-downloaded by `terraform init`, while the backend state
    /// file next to them is kept.
    fn detect_project(&self, dir: &Path, entries: &[DirEntryInfo]) -> Option<Vec<ProjectHit>> {
        let has_tf = entries
            .iter()
            .any(|e| !e.is_dir && (e.name.ends_with(".tf") || e.name.ends_with(".tf.json")));
        if !has_tf || !has_dir(entries, ".terraform") {
            return None;
        }
        let hits: Vec<_> = ["providers", "modules"]
            .into_iter()
            .map(|sub| dir.join(".terraform").join(sub))
            .filter(|p| p.symlink_metadata().is_ok_and(|m| m.is_dir()))
            .map(|path| ProjectHit {
                name: format!(".terraform/{}", path.file_name().unwrap().to_string_lossy()),
                path,
                kind: ArtifactKind::Dependencies,
                version: None,
            })
            .collect();
        (!hits.is_empty()).then_some(hits)
    }
}

/// `TF_PLUGIN_CACHE_DIR`, else `plugin_cache_dir` from the CLI config, else the default.
fn plugin_cache_dir() -> Option<PathBuf> {
    env_path(&["TF_PLUGIN_CACHE_DIR"], || {
        cli_config_file()
            .and_then(|f| std::fs::read_to_string(f).ok())
            .and_then(|s| parse_plugin_cache_dir(&s))
            .or_else(|| home_join(".terraform.d/plugin-cache"))
    })
}

fn cli_config_file() -> Option<PathBuf> {
    env_path(&["TF_CLI_CONFIG_FILE"], || {
        #[cfg(windows)]
        return dirs::config_dir().map(|d| d.join("terraform.rc"));
        #[cfg(not(windows))]
        return home_join(".terraformrc");
    })
}

/// `plugin_cache_dir = "..."` from HCL config text, with `$HOME` expanded.
fn parse_plugin_cache_dir(config: &str) -> Option<PathBuf> {
    let line = config
        .lines()
        .map(str::trim)
        .find(|l| l.starts_with("plugin_cache_dir"))?;
    let value = line.split_once('=')?.1.trim().trim_matches('"');
    let value = match dirs::home_dir() {
        Some(h) => value.replace("$HOME", &h.to_string_lossy()),
        None => value.to_string(),
    };
    (!value.is_empty()).then(|| PathBuf::from(value))
}

/// One artifact per `<host>/<namespace>/<type>/<version>` in the plugin cache.
fn list_plugin_cache(cache: &Path) -> Vec<Artifact> {
    let mut out = Vec::new();
    for host in subdirs(cache) {
        for ns in subdirs(&host) {
            for ty in subdirs(&ns) {
                for ver in subdirs(&ty) {
                    let name = [&host, &ns, &ty]
                        .map(|p| p.file_name().unwrap().to_string_lossy().into_owned())
                        .join("/");
                    out.push(Artifact {
                        provider: "terraform".into(),
                        name,
                        version: Some(ver.file_name().unwrap().to_string_lossy().into()),
                        size: dir_size(&ver).bytes,
                        path: ver,
                        scope: Scope::Cache,
                        kind: ArtifactKind::Cache,
                        last_used: None,
                        stale: false,
                        safety: Default::default(),
                        safety_reason: String::new(),
                    });
                }
            }
        }
    }
    out
}

/// Real (non-symlink) child directories of `dir`; empty when unreadable.
pub(crate) fn subdirs(dir: &Path) -> Vec<PathBuf> {
    let Ok(rd) = std::fs::read_dir(dir) else {
        return Vec::new();
    };
    let mut v: Vec<_> = rd
        .flatten()
        .filter(|e| e.file_type().is_ok_and(|t| t.is_dir()))
        .map(|e| e.path())
        .collect();
    v.sort();
    v
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use std::fs;

    pub(crate) fn entries(dir: &Path) -> Vec<DirEntryInfo> {
        fs::read_dir(dir)
            .unwrap()
            .map(|e| {
                let e = e.unwrap();
                DirEntryInfo {
                    name: e.file_name().to_string_lossy().into(),
                    is_dir: e.file_type().unwrap().is_dir(),
                }
            })
            .collect()
    }

    #[test]
    fn detects_providers_and_modules() {
        let tmp = tempfile::tempdir().unwrap();
        let d = tmp.path();
        fs::write(d.join("main.tf"), "").unwrap();
        fs::create_dir_all(d.join(".terraform/providers/registry.terraform.io")).unwrap();
        fs::create_dir_all(d.join(".terraform/modules/vpc")).unwrap();
        fs::write(d.join(".terraform/terraform.tfstate"), "{}").unwrap();

        let hits = Terraform.detect_project(d, &entries(d)).unwrap();
        let names: Vec<_> = hits.iter().map(|h| h.name.as_str()).collect();
        assert_eq!(names, [".terraform/providers", ".terraform/modules"]);
        assert_eq!(hits[0].path, d.join(".terraform/providers"));
    }

    #[test]
    fn ignores_dirs_without_tf_files_or_terraform_dir() {
        let tmp = tempfile::tempdir().unwrap();
        let d = tmp.path();
        fs::create_dir_all(d.join(".terraform/providers")).unwrap();
        assert!(Terraform.detect_project(d, &entries(d)).is_none());

        fs::write(d.join("main.tf"), "").unwrap();
        fs::remove_dir_all(d.join(".terraform")).unwrap();
        assert!(Terraform.detect_project(d, &entries(d)).is_none());
    }

    #[test]
    fn lists_plugin_cache_per_provider_version() {
        let tmp = tempfile::tempdir().unwrap();
        let c = tmp.path();
        let aws = "registry.terraform.io/hashicorp/aws";
        fs::create_dir_all(c.join(aws).join("5.0.0/darwin_arm64")).unwrap();
        fs::create_dir_all(c.join(aws).join("5.1.0/darwin_arm64")).unwrap();
        fs::write(c.join("stray-file"), "").unwrap();

        let got: Vec<_> = list_plugin_cache(c)
            .into_iter()
            .map(|a| (a.name, a.version.unwrap(), a.scope))
            .collect();
        assert_eq!(
            got,
            [
                (aws.to_string(), "5.0.0".to_string(), Scope::Cache),
                (aws.to_string(), "5.1.0".to_string(), Scope::Cache),
            ]
        );
        assert!(list_plugin_cache(&c.join("missing")).is_empty());
    }

    #[test]
    fn parses_plugin_cache_dir_from_cli_config() {
        let cfg = "disable_checkpoint = true\n  plugin_cache_dir = \"/opt/tf-cache\"\n";
        assert_eq!(parse_plugin_cache_dir(cfg), Some("/opt/tf-cache".into()));
        assert_eq!(parse_plugin_cache_dir("foo = 1"), None);
        let home = dirs::home_dir().unwrap();
        assert_eq!(
            parse_plugin_cache_dir(r#"plugin_cache_dir = "$HOME/.tfc""#),
            Some(PathBuf::from(format!("{}/.tfc", home.display())))
        );
    }

    #[test]
    fn plugin_cache_env_override_wins() {
        // Only this test touches TF_PLUGIN_CACHE_DIR.
        std::env::set_var("TF_PLUGIN_CACHE_DIR", "/tmp/vixist-tf-cache");
        assert_eq!(
            Terraform.global_locations(),
            [PathBuf::from("/tmp/vixist-tf-cache")]
        );
        std::env::remove_var("TF_PLUGIN_CACHE_DIR");
    }
}
