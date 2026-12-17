# Vixist: Project Plan

## Goal

A fast, lightweight desktop app for macOS and Windows that answers two questions:

1. What packages, caches and build artifacts exist on this machine?
2. How much disk space does each one use, and what can I safely remove?

Targets: app bundle under 15 MB, idle memory under 80 MB, a full scan of a typical `~/Projects` folder (~50 projects) in a few seconds, and near-instant reopen thanks to a scan cache.

## Non-goals (for v1)

- Package management (install, uninstall, upgrade) is not in v1. It arrives in M6, always through each manager's own CLI; Vixist never edits package-manager files itself.
- Linux support. The design should not block it, but it is not tested or shipped in v1.
- Dependency vulnerability auditing.

## Architecture

```
┌──────────────────────────┐   ┌───────────────────┐
│ app (Tauri 2 + Svelte)   │   │ cli (`vx`)        │
└────────────┬─────────────┘   └─────────┬─────────┘
             │  Tauri commands / events  │
             └───────────┬───────────────┘
                 ┌───────▼────────┐
                 │ core           │  scanner, sizing, cache, clean
                 └───────┬────────┘
                 ┌───────▼────────┐
                 │ providers      │  npm, pnpm, yarn, bun, terraform,
                 │                │  cargo, pip/uv, go, brew, winget...
                 └────────────────┘
```

### Crates

| Crate | Purpose | Key dependencies |
|---|---|---|
| `vixist-core` | Domain model, `Provider` trait, scanner, size calculation, cache, clean | `jwalk`, `rayon`, `filesize`, `rusqlite`, `trash`, `remove_dir_all`, `thiserror` |
| `vixist-providers` | One module per ecosystem implementing `Provider` | `serde_json`, `dirs`, `tokio::process` |
| `vixist-cli` | `vx` binary: `scan`, `list`, `clean` | `clap`, `ratatui`, `anyhow` |
| `vixist-app` | Tauri 2 desktop app | `tauri`, Svelte, TypeScript |

### Domain model (draft)

```rust
pub enum Scope { Global, Cache, Project(PathBuf) }

pub struct Artifact {
    pub provider: &'static str,
    pub name: String,
    pub version: Option<String>,
    pub path: PathBuf,
    pub scope: Scope,
    pub size: u64,
    pub last_used: Option<SystemTime>,
}

pub trait Provider: Send + Sync {
    fn id(&self) -> &'static str;
    fn global_locations(&self) -> Vec<PathBuf>;
    fn detect_project(&self, dir: &Path) -> Option<Vec<Artifact>>;
    fn list_global(&self) -> Result<Vec<Artifact>>;
    fn clean(&self, artifact: &Artifact, opts: &CleanOpts) -> Result<()>;
}
```

## Key technical decisions

### Scanning
- Walk the tree once in parallel (`jwalk`). At each directory, every provider gets a chance to `detect_project`.
- When a heavy artifact directory is found (`node_modules`, `target/`, `.terraform/`, `.venv`), size it as a whole and do not descend into it for detection.
- Respect a user-configurable ignore list and skip system folders by default.
- Stream results to the UI as they are found instead of waiting for the full scan.

### Sizing
- Use on-disk (allocated) size via `filesize`, not logical size.
- Deduplicate hardlinks by `(dev, inode)` on Unix and file index on Windows, so pnpm stores are not double counted.
- Never follow symlinks or Windows junctions.

### Caching
- Store scan results in SQLite with each directory's mtime.
- On rescan, only revisit directories whose mtime changed.
- Optional live updates with `notify` (later milestone).

### Global packages and caches
- Read metadata files directly where possible (e.g. `package.json` in the npm global root) instead of running `npm ls -g`, which costs ~300 ms per call.
- When a CLI call is unavoidable (`brew info --json=v2 --installed`, `winget export`, `docker system df`), run it async and in parallel, with a timeout.

| Ecosystem | Global / cache | Project |
|---|---|---|
| npm | npm global root, `~/.npm/_cacache`, `%APPDATA%\npm`, `%LOCALAPPDATA%\npm-cache` | `node_modules` |
| pnpm / yarn / bun | pnpm store, yarn cache, `~/.bun/install/cache` | `node_modules`, `.yarn/cache` |
| Terraform | `~/.terraform.d/plugin-cache`, `TF_PLUGIN_CACHE_DIR` | `.terraform/` |
| Rust | `~/.cargo/registry`, `~/.cargo/git`, `~/.rustup/toolchains` | `target/` |
| Python | pip cache, uv cache, pyenv, conda | `.venv`, `__pycache__` |
| Go | `GOMODCACHE` | |
| Java | `~/.m2`, `~/.gradle/caches` | `build/`, `.gradle/` |
| macOS | Homebrew, Xcode DerivedData, CocoaPods | |
| Windows | winget, scoop, Chocolatey | |
| Docker | images, volumes, build cache | |

### Cleaning
- Default: move to Trash / Recycle Bin (`trash`). Permanent delete is opt-in.
- Always show a dry-run summary with total space to be freed before acting.
- Prefer the ecosystem's own clean command when one exists (`npm cache clean --force`, `pnpm store prune`, `go clean -modcache`).
- Handle Windows long paths (`\\?\` prefix, `remove_dir_all`).
- Flag stale projects (no changes in N days, based on mtime or last git commit).

### Platform concerns
- macOS: scanning `~/Library` needs Full Disk Access. Detect missing permission and guide the user in-app.
- Windows: code signing to avoid SmartScreen warnings; MSI installer.
- macOS: Developer ID signing and notarization; DMG installer.

## M6: Package management

Install, uninstall, upgrade, purge and search global packages by calling each package manager's own CLI.

### PackageManager trait

A separate trait from the read-only `Provider` (`crates/core/src/package.rs`). Each manager says which operations it supports, validates a `PackageRef`, builds the exact `CleanCommand` for an operation, and lists installed packages, outdated packages and search hits. `protected()` returns a reason when a package must not be removed. All types are serde so the app and `--json` share them.

### Job runner

`crates/core/src/job.rs` runs one `CleanCommand` per job without a shell. One job runs per manager at a time and the rest wait in a queue. stdout and stderr lines stream through a channel, cancel kills the whole process tree, and every job has a timeout. When a job ends, the affected provider is rescanned and the operation is recorded (manager, op, package, command line, exit code, duration, timestamp) in an `operations` table in the SQLite cache.

### Safety rules

- No shell: always `Command::new(program).args(..)`, never `sh -c` or `cmd /c` with joined strings.
- Every package name passes the per-manager validator in `crates/core/src/validate.rs` before a command is built. Names starting with `-`, spaces, quotes and shell metacharacters are rejected.
- Never run `sudo` and refuse to run as root. On npm `EACCES`, suggest changing the npm prefix instead.
- Every operation is previewed as the exact command line before it runs; the CLI asks for confirmation unless `--yes`.
- Protected packages (npm, corepack, the manager itself, brew formulae other installed formulae depend on) cannot be removed.
- Chocolatey needs admin: Vixist relaunches `vx op run <id>` through UAC (`ShellExecuteExW` with verb `runas`) and tails a log file for progress.
- Leftover app data after uninstall is only offered as candidates the user ticks one by one, and it goes to the Trash, never permanent delete.

### Commands per manager

| Manager | List | Outdated | Install | Uninstall | Upgrade | Purge | Search |
|---|---|---|---|---|---|---|---|
| npm | npm provider (global root) | `npm outdated -g --json` | `npm i -g pkg[@ver]` | `npm uninstall -g pkg` | `npm update -g pkg` | | registry.npmjs.org search API |
| pnpm | `pnpm ls -g --json` | `pnpm outdated -g` | `pnpm add -g pkg` | `pnpm remove -g pkg` | `pnpm update -g pkg` | | |
| yarn (classic) | `yarn global list` | | `yarn global add pkg` | `yarn global remove pkg` | `yarn global upgrade pkg` | | |
| bun | `bun pm ls -g` | | `bun add -g pkg` | `bun remove -g pkg` | `bun add -g pkg@latest` | | |
| Homebrew | `brew info --json=v2 --installed` | `brew outdated --json=v2` | `brew install [--cask] pkg` | `brew uninstall [--cask] pkg` | `brew upgrade [--cask] pkg` | `brew uninstall --cask --zap pkg` | formulae.brew.sh JSON API, cached |
| Chocolatey | `choco list -r` | `choco outdated -r` | `choco install -y pkg` | `choco uninstall -y pkg` | `choco upgrade -y pkg` | | `choco search -r` |
| winget | `winget list` | `winget upgrade` | `winget install --id X -e --accept-source-agreements --accept-package-agreements` | `winget uninstall --id X` | `winget upgrade --id X -e` | | `winget search` |
| scoop | `scoop list` | `scoop status` | `scoop install pkg` | `scoop uninstall pkg` | `scoop update pkg` | `scoop uninstall -p pkg` | `scoop search` |
| cargo | `cargo install --list` | | `cargo install pkg` | `cargo uninstall pkg` | `cargo install pkg` | | `cargo search` |
| uv tool | `uv tool list` | | `uv tool install pkg` | `uv tool uninstall pkg` | `uv tool upgrade pkg` | | |
| pipx | `pipx list --json` | | `pipx install pkg` | `pipx uninstall pkg` | `pipx upgrade pkg` | | |

Managers that are not installed are skipped. Text output (winget, choco, scoop) is parsed by functions that are tested on every OS with fixture output.

## Milestones

| Milestone | Scope | Exit criteria |
|---|---|---|
| **M0: Foundation** | Workspace, CI, lint, core model | `cargo test` and clippy pass on macOS and Windows in CI |
| **M1: Core scanner + CLI** | Parallel scan, sizing, project detection for npm / terraform / cargo / python, `vx scan` | `vx scan ~/Projects` prints a correct size table on both OSes |
| **M2: Global providers + cache** | Global and cache providers, SQLite cache, incremental rescan, clean with Trash | Rescan of unchanged tree under 1 s; clean works with dry-run |
| **M3: Desktop app** | Tauri 2 shell, overview, provider list, project list, treemap, clean flow, settings | All CLI features usable from the app |
| **M4: More ecosystems** | Homebrew, winget, scoop, Docker, Go, Java, Xcode | Each provider has tests with fixture directories |
| **M5: Release** | Icons, signing, notarization, installers, auto-update, docs | Signed DMG and MSI published on GitHub Releases |
| **M6: Package management** | `PackageManager` trait, job runner, name validation, npm / brew / choco / winget / scoop / pnpm / yarn / bun / cargo / uv / pipx, app Packages view, `vx install` and friends | Install and uninstall of a tiny package works end to end from the CLI and the app on macOS; Windows managers compile and pass parser tests in CI |

## Risks

| Risk | Mitigation |
|---|---|
| Deleting something the user still needs | Trash by default, dry-run, clear labels for global vs project, never delete outside detected artifact paths |
| Wrong size totals (hardlinks, symlinks, APFS clones) | Inode dedup, no symlink following, compare against `du` / Explorer in tests |
| Slow scans on huge trees | Skip known heavy dirs after sizing, cache by mtime, stream results |
| Package manager paths change between versions | Read env overrides and config files, fall back to CLI query, cover with fixture tests |
| macOS permission prompts | Detect and explain Full Disk Access instead of failing silently |
