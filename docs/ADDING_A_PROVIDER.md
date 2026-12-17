# Adding a provider

Each ecosystem (npm, Cargo, Homebrew, ...) is a **provider**: a type implementing the `Provider` trait from `vixist-core`. The scanner, cache, clean engine, CLI and app all work through that trait, so adding an ecosystem means adding one file in `crates/providers/src/` and nothing else.

## The trait

From [`crates/core/src/provider.rs`](../crates/core/src/provider.rs):

```rust
pub trait Provider: Send + Sync {
    fn id(&self) -> &'static str;
    fn display_name(&self) -> &'static str;

    fn global_locations(&self) -> Vec<PathBuf> { Vec::new() }
    fn detect_project(&self, dir: &Path, entries: &[DirEntryInfo]) -> Option<Vec<ProjectHit>> { None }
    fn list_global(&self) -> Result<Vec<Artifact>> { Ok(Vec::new()) }
    fn native_clean_command(&self, artifact: &Artifact) -> Option<CleanCommand> { None }
}
```

Only `id` and `display_name` are required. Implement the rest as your ecosystem needs.

| Method | What it does |
|---|---|
| `id` | Short, stable id, the same as the module name (`"npm"`). Stored in `Artifact::provider` and used by `--provider`. Must be unique. |
| `display_name` | Name shown in the UI (`"Homebrew"`). |
| `global_locations` | Global and cache directories this provider owns, with env overrides already resolved. |
| `detect_project` | Called by the walker for every directory, with its direct entries. Return the artifact directories found there (`ProjectHit`), or `None` if `dir` is not a project of this ecosystem. |
| `list_global` | Global packages, caches and toolchains as `Artifact`s, with `size` filled in. A missing location is not an error: return an empty list. |
| `native_clean_command` | The ecosystem's own clean command when it is better than deleting files (e.g. `npm cache clean --force`, `docker system prune`). |

### `detect_project` rules

- It runs for every directory on disk, so keep it cheap: look at `entries` only. No sizing, no recursion, no shelling out. Reading one small manifest (e.g. `package.json` for a version) is fine.
- `entries` are `DirEntryInfo { name, is_dir }`. Symlinks are never reported as directories.
- Each `ProjectHit { path, name, kind, version }` must point inside `dir`. The walker sizes `path`, builds an `Artifact` with `scope = Scope::Project(dir)`, and does not descend into `path`.

### `list_global` rules

- Build each `Artifact` with `scope: Scope::Global` (installed packages, toolchains) or `Scope::Cache` (re-downloadable caches), and an `ArtifactKind` (`Package`, `Dependencies`, `Cache`, `BuildOutput`, `Toolchain`, `Other`).
- Fill `size` with `vixist_core::size::dir_size(&path).bytes`.
- Set `last_used` when you can get it cheaply (e.g. a directory mtime); otherwise `None`.
- `Artifact::path` is the only path the clean engine may remove, so make it exactly the directory to delete.
- Return `Error::Provider { provider, message }` for real failures. Each provider runs in parallel and one failing does not stop the others.

## Helpers

[`crates/providers/src/util.rs`](../crates/providers/src/util.rs) has:

- `env_path(&["VAR", ...], fallback)`: first non-empty env var as a path, else `fallback()`. Always check overrides first.
- `home_join("rel/path")`: a path under the home directory.
- `read_json(&path)`: parse a JSON file.
- `has_file(entries, name)` and `has_dir(entries, name)`: check directory entries.

Resolve OS directories with the `dirs` crate (`dirs::cache_dir()`, `dirs::data_local_dir()`, ...), never hard-coded strings.

## Step by step

1. Create `crates/providers/src/<id>.rs`:

   ```rust
   //! Deno: DENO_DIR cache.

   use std::path::{Path, PathBuf};

   use vixist_core::{Artifact, ArtifactKind, DirEntryInfo, ProjectHit, Provider, Result, Scope};

   use crate::util::{env_path, has_dir, has_file};

   pub struct Deno;

   impl Deno {
       fn cache_dir() -> Option<PathBuf> {
           env_path(&["DENO_DIR"], || dirs::cache_dir().map(|d| d.join("deno")))
       }
   }

   impl Provider for Deno {
       fn id(&self) -> &'static str {
           "deno"
       }

       fn display_name(&self) -> &'static str {
           "Deno"
       }

       fn global_locations(&self) -> Vec<PathBuf> {
           Self::cache_dir().into_iter().collect()
       }

       fn detect_project(&self, dir: &Path, entries: &[DirEntryInfo]) -> Option<Vec<ProjectHit>> {
           if !has_file(entries, "deno.json") || !has_dir(entries, "node_modules") {
               return None;
           }
           Some(vec![ProjectHit {
               path: dir.join("node_modules"),
               name: "node_modules".into(),
               kind: ArtifactKind::Dependencies,
               version: None,
           }])
       }

       fn list_global(&self) -> Result<Vec<Artifact>> {
           let Some(path) = Self::cache_dir().filter(|p| p.is_dir()) else {
               return Ok(Vec::new());
           };
           Ok(vec![Artifact {
               provider: self.id().into(),
               name: "Deno cache".into(),
               version: None,
               size: vixist_core::size::dir_size(&path).bytes,
               path,
               scope: Scope::Cache,
               kind: ArtifactKind::Cache,
               last_used: None,
               stale: false,
           }])
       }
   }
   ```

2. Register it in [`crates/providers/src/lib.rs`](../crates/providers/src/lib.rs): add `pub mod deno;` and `Box::new(deno::Deno)` to `all()`. For an OS-specific ecosystem, put both behind `#[cfg(target_os = "macos")]` or `#[cfg(target_os = "windows")]`.

3. Add tests in the same file. Use `tempfile::tempdir()` fixtures and never read the real home directory:

   ```rust
   #[cfg(test)]
   mod tests {
       use super::*;

       #[test]
       fn detects_node_modules_next_to_deno_json() {
           let dir = tempfile::tempdir().unwrap();
           let entries = [
               DirEntryInfo { name: "deno.json".into(), is_dir: false },
               DirEntryInfo { name: "node_modules".into(), is_dir: true },
           ];
           let hits = Deno.detect_project(dir.path(), &entries).unwrap();
           assert_eq!(hits[0].path, dir.path().join("node_modules"));
       }
   }
   ```

   To test env overrides, point the env var at a tempdir in a test that does not run in parallel with other tests reading the same variable.

4. Run the checks:

   ```bash
   cargo fmt --all
   cargo clippy --workspace --all-targets -- -D warnings
   cargo test --workspace
   ```

5. Add the provider id to the list in [USAGE.md](USAGE.md).

## Do and don't

- Prefer reading files on disk over running the ecosystem's CLI. If you must shell out (`brew`, `docker`, `winget`), handle a missing binary by returning an empty list, and keep the call short.
- Never follow symlinks or junctions, and never return a path outside what the ecosystem owns.
- No Tauri imports: `vixist-providers` is shared by the CLI and the app.
