<p align="center">
  <img src="assets/brand/icon.svg" alt="Vixist icon" width="128" height="128">
</p>

<h1 align="center">Vixist</h1>

<p align="center"><em>See what exists on your disk.</em></p>

Vixist is a desktop app for macOS and Windows that shows the packages installed on your machine and how much disk space they take: global packages, package manager caches, and project artifacts (`node_modules`, `.terraform`, `target/`, ...). It lets you clean them up safely.

Built with Rust and Tauri 2.

**Status:** early development (pre-1.0). The workspace, CLI skeleton, desktop shell and release pipeline exist; scanning and cleaning are being built. See [TASK.md](TASK.md) for progress.

## Features

- **Project artifacts**: finds `node_modules`, `.venv`, `.terraform`, Rust `target/`, `__pycache__` and more under the folders you choose.
- **Global packages and caches**: npm, pnpm, yarn, bun, Cargo and rustup, pip and uv, Terraform, Go, Maven and Gradle, Docker, plus Homebrew and Xcode on macOS, winget, scoop and Chocolatey on Windows.
- **Real sizes**: on-disk size with hardlinks counted once. Symlinks and junctions are never followed.
- **Stale projects**: flags projects you have not touched in a while (90 days by default).
- **Safe cleaning**: dry-run first, moves to Trash / Recycle Bin by default, and only removes paths Vixist detected itself.
- **Desktop app and CLI**: the Tauri app and the `vx` command share the same core.

## Screenshots

_Coming soon._

<!-- Add screenshots to assets/screenshots/ and reference them here, e.g.
![Overview](assets/screenshots/overview.png)
-->

## Install

Download the latest build from [GitHub Releases](https://github.com/tranvix0910/vixist/releases/latest):

| OS | App | CLI |
|---|---|---|
| macOS (Apple Silicon and Intel) | `Vixist_<version>_universal.dmg` | `vx-<tag>-aarch64-apple-darwin.tar.gz` or `vx-<tag>-x86_64-apple-darwin.tar.gz` |
| Windows (x64) | `Vixist_<version>_x64_en-US.msi` or `Vixist_<version>_x64-setup.exe` | `vx-<tag>-x86_64-pc-windows-msvc.zip` |

The app updates itself when a new release is published. To build from source, see [CONTRIBUTING.md](CONTRIBUTING.md).

## CLI

```bash
vx scan ~/Projects                       # find project artifacts
vx list --provider npm                   # global packages and caches
vx clean ~/Projects/old/node_modules --dry-run
vx clean ~/Projects/old/node_modules     # moves to Trash
```

Add `--json` to `scan` and `list` for machine-readable output. Full guide: [docs/USAGE.md](docs/USAGE.md).

## Documentation

- [Usage guide](docs/USAGE.md): the app and the `vx` CLI
- [Adding a provider](docs/ADDING_A_PROVIDER.md): support a new ecosystem
- [Contributing](CONTRIBUTING.md)
- [Releasing](docs/RELEASING.md): release pipeline, signing and secrets
- [Plan](docs/PLAN.md) and [tasks](TASK.md)

## License

[MIT](LICENSE)
