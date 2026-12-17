# CLAUDE.md

Guidance for Claude Code when working in this repository.

## Project

**Vixist** is a desktop app (macOS + Windows) that lists installed packages and the disk space they use: global packages, package manager caches, and project artifacts (`node_modules`, `.terraform`, `target/`, `.venv`, ...). It can clean them up safely.

- Language: Rust (edition 2021, stable toolchain)
- UI: Tauri 2, frontend in Svelte + TypeScript
- Detailed plan: [docs/PLAN.md](docs/PLAN.md)
- Task tracking: [TASK.md](TASK.md), each task maps to a GitHub issue

**Current state:** M0 to M4 are done: scanner, providers, SQLite cache, safe clean, the `vx` CLI and the redesigned desktop app. M5 release automation (release-please, updater key, Homebrew tap) is in place. M6 package management (install, uninstall, upgrade through each manager's CLI) is in progress (see TASK.md).

## Planned layout

```
vixist/
├── Cargo.toml            # workspace
├── crates/
│   ├── core/             # Provider trait, Artifact model, scanner, sizing, cache, clean
│   ├── providers/        # npm, pnpm, yarn, terraform, cargo, pip, brew, winget, ...
│   ├── cli/              # `vx` binary (clap + ratatui), shares core
│   └── app/              # Tauri 2 app
│       ├── src/          # Svelte frontend
│       └── src-tauri/    # Rust commands calling into core
├── docs/
├── TASK.md
└── CLAUDE.md
```

## Commands (available once code exists)

```bash
cargo build --workspace
cargo test --workspace
cargo clippy --workspace --all-targets -- -D warnings
cargo fmt --all
cargo run -p vixist-cli -- scan ~/Projects
cd crates/app && npm run tauri dev
```

## Conventions

- Everything in the repo (code, comments, docs, commits, issues) is written in English.
- `core` and `providers` must not depend on Tauri. All scanning, sizing and deletion logic lives there so the CLI and the app share it.
- Each ecosystem is a `Provider`. Add an ecosystem by adding a provider, not by changing the scanner.
- Prefer reading files on disk over shelling out to external CLIs (`npm`, `brew`, ...). Shell out only when there is no alternative, and run those calls in parallel.
- Resolve OS paths with the `dirs` crate, and always check override env vars first (`NPM_CONFIG_CACHE`, `CARGO_HOME`, `TF_PLUGIN_CACHE_DIR`, `GOMODCACHE`, ...).
- Sizes are actual on-disk sizes, with hardlinks deduplicated by inode / file index. Never follow symlinks or junctions.
- Deletion goes to the Trash / Recycle Bin by default (`trash` crate). Permanent delete is a separate option, and dry-run is always available.
- Code must build and run on both macOS and Windows. Put OS-specific logic behind `#[cfg(target_os = ...)]`.
- Errors: `thiserror` in library crates, `anyhow` in binaries.

## Workflow

- Every task in `TASK.md` has a matching GitHub issue (`#N`).
- When a task is done, tick it in `TASK.md` and commit right away using Conventional Commits, with `Closes #N` or `Refs #N`.
  - Example: `feat(core): add Provider trait and Artifact model (Closes #4)`
- One commit per task. Do not bundle several tasks into one commit.
