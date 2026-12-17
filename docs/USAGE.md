# Using Vixist

Vixist ships as a desktop app and as the `vx` command line tool. Both use the same core, so they find the same things.

> Vixist is pre-1.0. Some features below are still being built; see [TASK.md](../TASK.md) for status.

## What Vixist finds

| Kind | Examples |
|---|---|
| Project dependencies | `node_modules`, `.venv`, `.terraform` |
| Build output | `target/` (Rust), `__pycache__`, Xcode DerivedData |
| Package manager caches | npm `_cacache`, pnpm store, yarn and bun caches, Cargo registry, pip and uv caches, Terraform plugin cache, Go module cache, Maven and Gradle caches |
| Global packages and toolchains | npm global packages, rustup toolchains, Homebrew (macOS), winget / scoop / Chocolatey (Windows), Docker images and volumes |

Sizes are real on-disk sizes, with hardlinks counted once (so a pnpm store is not counted twice). Vixist never follows symlinks or junctions.

## Desktop app

Install the app from [GitHub Releases](https://github.com/tranvix0910/vixist/releases/latest): the `.dmg` on macOS, the `.msi` or `-setup.exe` on Windows. Release builds update themselves when a new version is published.

The sidebar has these screens:

- **Overview**: total reclaimable space, split by provider and by kind.
- **Projects**: project artifacts found under your scan folders, grouped by project. Projects not touched for a while are marked **stale**.
- **Global & caches**: global packages, toolchains and package manager caches.
- **Treemap**: disk usage as a treemap, to spot the big items.
- **Settings**: scan folders, ignore patterns, stale threshold, delete mode and theme.

To clean, select items and click **Clean**. Vixist shows a plan with the total size first. By default items go to the Trash (macOS) or Recycle Bin (Windows), so you can restore them. Permanent delete is a separate option in Settings.

### macOS: Full Disk Access

macOS blocks apps from reading some folders (Library containers, Mail, ...) unless they have Full Disk Access. Without it, Vixist still works but may miss some caches. To grant it: **System Settings > Privacy & Security > Full Disk Access**, turn on **Vixist**, then restart the app.

## `vx` command line

Download the archive for your OS from [GitHub Releases](https://github.com/tranvix0910/vixist/releases/latest), extract `vx` (or `vx.exe`) and put it on your `PATH`. Or build it from source:

```bash
cargo install --path crates/cli
```

### `vx scan`

Scan folders for project artifacts. With no path, it scans the current directory.

```bash
vx scan ~/Projects ~/work
vx scan --provider npm --provider cargo   # only these providers
vx scan ~/Projects --json                 # machine-readable output
```

### `vx list`

List global packages, toolchains and package manager caches.

```bash
vx list
vx list --provider npm
vx list --json
```

### `vx clean`

Remove artifacts. Each path must be something Vixist detected; anything else is refused. Items go to the Trash / Recycle Bin unless you pass `--permanent`.

```bash
vx clean ~/Projects/old-app/node_modules --dry-run   # show what would be removed
vx clean ~/Projects/old-app/node_modules
vx clean ~/Projects/old-app/target --permanent
```

Provider ids for `--provider`: `npm`, `pnpm`, `yarn`, `bun`, `terraform`, `cargo`, `python`, `docker`, `go`, `java`, plus `homebrew` and `xcode` on macOS, and `winget`, `scoop` and `chocolatey` on Windows.

Run `vx --help` or `vx <command> --help` for all options.

## Files and environment variables

| What | Default location | Override |
|---|---|---|
| Settings | macOS: `~/Library/Application Support/vixist/settings.json`; Windows: `%APPDATA%\vixist\settings.json` | `VIXIST_CONFIG_DIR` |
| Scan cache | macOS: `~/Library/Application Support/vixist/cache.sqlite`; Windows: `%LOCALAPPDATA%\vixist\cache.sqlite` | `VIXIST_DATA_DIR` |

Providers honor each ecosystem's own overrides, for example `NPM_CONFIG_CACHE`, `CARGO_HOME`, `RUSTUP_HOME`, `TF_PLUGIN_CACHE_DIR` and `GOMODCACHE`.
