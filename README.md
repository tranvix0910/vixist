<p align="center">
  <img src="assets/brand/icon.svg" alt="Vixist icon" width="112" height="112">
</p>

<h1 align="center">Vixist</h1>

<p align="center">
  <strong>See what your dev tools leave on disk, and clean it safely.</strong><br>
  A desktop app and CLI for macOS and Windows, built with Rust and Tauri 2.
</p>

<p align="center">
  <a href="https://github.com/tranvix0910/vixist/releases/latest"><img alt="Latest release" src="https://img.shields.io/github/v/release/tranvix0910/vixist?color=c2410c"></a>
  <a href="https://github.com/tranvix0910/vixist/actions/workflows/ci.yml"><img alt="CI" src="https://img.shields.io/github/actions/workflow/status/tranvix0910/vixist/ci.yml?branch=main&label=CI"></a>
  <img alt="Platforms" src="https://img.shields.io/badge/platform-macOS%20%7C%20Windows-555">
  <a href="LICENSE"><img alt="MIT license" src="https://img.shields.io/github/license/tranvix0910/vixist?color=555"></a>
</p>

<p align="center">
  <a href="#install">Install</a> ·
  <a href="#features">Features</a> ·
  <a href="#cli">CLI</a> ·
  <a href="#supported-tools">Supported tools</a> ·
  <a href="docs/USAGE.md">Usage guide</a>
</p>

<p align="center">
  <img src="assets/screenshots/overview.png" alt="Vixist overview: disk map, usage over time, space by tool and the largest items" width="900">
</p>

Every `npm install`, `cargo build` and `terraform init` leaves something behind: `node_modules`, `target/`, `.venv`, `.terraform`, plus caches that grow for years. Vixist finds all of it, shows the real size of each item, tells you what is safe to remove, and moves it to the Trash or Recycle Bin.

## Features

### Projects and caches in one place

Vixist scans the folders you choose for project artifacts and reads the global folders and caches of each package manager. Sizes are real on-disk sizes, with hardlinks counted once. Symlinks and junctions are never followed, and a scan stays on one disk, so network mounts are skipped.

<p align="center">
  <img src="assets/screenshots/projects.png" alt="Projects view: node_modules, target and .venv folders with size, last use and a safety rating" width="900">
</p>

### Every item has a safety rating

| Rating | Meaning |
| --- | --- |
| **Safe** | A cache or build output that the tool rebuilds on its own. |
| **Review** | Slow to restore or possibly in use, such as a pnpm store or an installed toolchain. |
| **Keep** | Holds data you cannot get back, such as Docker volumes or folders inside backups. Vixist refuses to clean it. |

Projects you have not touched for 90 days (configurable) are also marked **Stale**. Filters show only one rating, only stale items or only one tool.

<p align="center">
  <img src="assets/screenshots/caches.png" alt="Global and caches view: caches from pnpm, Docker, uv, Homebrew, npm, Cargo and more, each with a safety rating" width="900">
</p>

### Clean in one click

Click **Reclaimable** to select every Safe item, then confirm. Before anything is removed, Vixist lists exactly what will go. While it runs, you see the current item, the number of files removed and the space freed.

- Items go to the Trash or Recycle Bin by default. Permanent delete is a separate mode with its own confirmation.
- Vixist only removes paths it found itself, and never items rated Keep.
- When a tool has its own clean command (`npm cache clean`, `brew cleanup`, `uv cache clean`, ...), Vixist runs it first.

<p align="center">
  <img src="assets/screenshots/clean.png" alt="Clean dialog listing the selected items, the space to free and the delete mode" width="900">
</p>

### Track usage over time

The disk map at the top of the Overview shows the whole disk as 200 cells: what you can reclaim, what else Vixist tracks, everything else and free space.

The Overview keeps an hourly history of how much space your tools use. **Usage** shows the total over 7 days, 30 days, 90 days or a year, split into projects, caches and global packages. **Change** shows how much each period grew or shrank. Green marks under the axis show each clean and how much it freed. Next to it, a ring shows which tools take the space, and clicking a tool opens its items.

<p align="center">
  <img src="assets/screenshots/history.png" alt="Pixel chart of disk usage over 90 days next to a pixel ring of space by tool" width="900">
</p>

History starts with the first scan after you install or update Vixist.

### See where the space goes

The treemap groups every item by tool. Caches and stale projects are drawn brighter. Click a group to zoom in.

<p align="center">
  <img src="assets/screenshots/treemap.png" alt="Treemap of disk usage grouped by Python, pnpm, Cargo, npm, Terraform, Docker and Homebrew" width="900">
</p>

### Manage global packages

The Packages view lists global packages from npm, pnpm, yarn, bun, Cargo, uv, pipx, Homebrew, winget, scoop and Chocolatey. You can see which ones have updates, upgrade or uninstall them, and search for new ones. Vixist runs each manager's own CLI and streams its output.

<p align="center">
  <img src="assets/screenshots/packages.png" alt="Packages view: installed npm global packages with their current and latest version" width="900">
</p>

### Fast rescans

Results are cached in a local SQLite database. A rescan skips folders that have not changed, so it takes seconds instead of minutes, and the last results are there as soon as you reopen the app.

## Install

### macOS

With [Homebrew](https://brew.sh):

```bash
brew install --cask tranvix0910/tap/vixist   # desktop app
brew install tranvix0910/tap/vx              # vx command line tool
```

Or download `Vixist_<version>_universal.dmg` (Apple Silicon and Intel) from [GitHub Releases](https://github.com/tranvix0910/vixist/releases/latest) and drag Vixist to Applications.

**First launch:** Vixist is not notarized by Apple yet, so macOS blocks it the first time you open it.

1. Open Vixist and click **Done** on the warning.
2. Open **System Settings > Privacy & Security**, scroll down and click **Open Anyway** next to "Vixist was blocked".
3. Confirm with your password or Touch ID. macOS remembers this, so later launches and updates open normally.

The `vx` command installed with Homebrew is not affected.

### Windows

Download `Vixist_<version>_x64-setup.exe` or `Vixist_<version>_x64_en-US.msi` from [GitHub Releases](https://github.com/tranvix0910/vixist/releases/latest) and run it.

**First launch:** the installer is not code-signed yet, so Microsoft Defender SmartScreen shows "Windows protected your PC". Click **More info**, then **Run anyway**.

The `vx` CLI for Windows is `vx-<tag>-x86_64-pc-windows-msvc.zip` on the same page. Unzip it and put `vx.exe` on your `PATH`.

### Updates

The app checks for updates at startup and installs them itself. Homebrew users can also run `brew upgrade`.

## CLI

The `vx` command uses the same core as the app.

```bash
vx scan ~/Projects                          # find project artifacts
vx list --global                            # global packages and caches
vx clean ~/Projects/old/node_modules --dry-run
vx clean ~/Projects/old/node_modules        # moves to Trash
```

Package management:

```bash
vx outdated                                 # packages with a newer version
vx upgrade --all
vx install npm:typescript@5.4
vx uninstall brew:wget
vx search npm eslint
```

Add `--json` to `scan` and `list` for machine-readable output. Run `vx help <command>` for every option, or read the [usage guide](docs/USAGE.md).

## Supported tools

| Ecosystem | Project artifacts | Global packages and caches |
| --- | --- | --- |
| JavaScript | `node_modules` | npm, pnpm, yarn, bun |
| Python | `.venv`, `__pycache__` | pip, uv, pipx |
| Rust | `target/` | Cargo registry, rustup toolchains |
| Terraform | `.terraform` | plugin cache |
| Java | Maven and Gradle build output | `~/.m2`, Gradle caches |
| Go | | module and build cache |
| Docker | | images, build cache, volumes |
| macOS | | Homebrew, Xcode DerivedData, simulators, device support |
| Windows | | winget, scoop, Chocolatey |

Each ecosystem is a provider. To add one, see [Adding a provider](docs/ADDING_A_PROVIDER.md).

## Build from source

You need Rust (stable) and Node.js 22.

```bash
git clone https://github.com/tranvix0910/vixist.git
cd vixist
cargo test --workspace
cd crates/app && npm install && npm run tauri dev
```

Layout, conventions and release steps are in [CONTRIBUTING.md](CONTRIBUTING.md) and [docs/RELEASING.md](docs/RELEASING.md).

## Documentation

- [Usage guide](docs/USAGE.md): the app and the `vx` CLI
- [Adding a provider](docs/ADDING_A_PROVIDER.md): support a new ecosystem
- [Contributing](CONTRIBUTING.md)
- [Releasing](docs/RELEASING.md): release pipeline, signing and secrets
- [Plan](docs/PLAN.md) and [tasks](TASK.md)

## License

[MIT](LICENSE)

Provider logos come from [Simple Icons](https://simpleicons.org) (CC0-1.0). npm, Terraform, Docker, Homebrew and the other names and logos are trademarks of their owners and are shown only to identify each tool. Screenshots use sample data.
