# Contributing to Vixist

Thanks for helping. Vixist is a Rust + Tauri 2 desktop app for macOS and Windows, plus the `vx` CLI.

## Setup

You need:

- Rust stable (`rustup` installs the right toolchain from `rust-toolchain.toml`)
- Node.js 22 or newer, with npm
- The [Tauri 2 prerequisites](https://v2.tauri.app/start/prerequisites/) for your OS (Xcode Command Line Tools on macOS; MSVC Build Tools and WebView2 on Windows)

```bash
git clone https://github.com/tranvix0910/vixist
cd vixist/crates/app && npm ci && npm run build && cd ../..
cargo build --workspace
```

The Tauri crate embeds the built frontend, so run `npm run build` in `crates/app` once before the first `cargo` build.

## Layout

| Path | What |
|---|---|
| `crates/core` | Artifact model, `Provider` trait, scanner, sizing, cache, clean engine, settings |
| `crates/providers` | One file per ecosystem (npm, cargo, brew, ...) |
| `crates/cli` | The `vx` binary |
| `crates/app` | Tauri app: Svelte frontend in `src/`, Rust commands in `src-tauri/` |
| `docs/` | [Plan](docs/PLAN.md), [usage](docs/USAGE.md), [adding a provider](docs/ADDING_A_PROVIDER.md), [releasing](docs/RELEASING.md) |

`core` and `providers` must not depend on Tauri, so the CLI and the app share all logic.

## Running

```bash
cargo run -p vixist-cli -- scan ~/Projects
cd crates/app && npm run tauri dev
```

## Before you open a pull request

```bash
cargo fmt --all
cargo clippy --workspace --all-targets -- -D warnings
cargo test --workspace
cd crates/app && npm run check
```

CI runs the same checks on macOS and Windows.

## Guidelines

- Write everything (code, comments, docs, commits, issues) in English.
- Code must build on macOS and Windows. Put OS-specific code behind `#[cfg(target_os = "...")]`.
- Resolve paths with the `dirs` crate and check override env vars first (`CARGO_HOME`, `NPM_CONFIG_CACHE`, ...).
- Never follow symlinks or junctions. Never delete anything outside a path Vixist detected. Deletion goes to the Trash / Recycle Bin by default.
- Errors: `thiserror` in library crates, `anyhow` in binaries. No `unsafe`.
- Non-trivial logic needs a test. Use `tempfile` fixtures; tests must never touch real user data.
- New ecosystem? See [docs/ADDING_A_PROVIDER.md](docs/ADDING_A_PROVIDER.md).

## Commits and issues

- Work is tracked in [TASK.md](TASK.md); each task has a GitHub issue.
- Use [Conventional Commits](https://www.conventionalcommits.org/): `feat(providers): add Deno provider (Closes #42)`.
- One commit per task. Use `Closes #N` when the issue is fully done, `Refs #N` otherwise, and tick the task in `TASK.md` in the same commit.

By contributing you agree that your contributions are licensed under the [MIT License](LICENSE).
