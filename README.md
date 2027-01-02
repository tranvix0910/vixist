<p align="center">
  <img src="assets/media/banner.gif" alt="Vixist. See what your dev tools leave on disk, and clean it safely." width="100%">
</p>

<p align="center">
  <a href="https://github.com/tranvix0910/vixist/releases/latest"><img alt="Latest release" src="https://img.shields.io/github/v/release/tranvix0910/vixist?color=c2410c"></a>
  <a href="https://github.com/tranvix0910/vixist/actions/workflows/ci.yml"><img alt="CI" src="https://img.shields.io/github/actions/workflow/status/tranvix0910/vixist/ci.yml?branch=main&label=CI"></a>
  <img alt="Platforms" src="https://img.shields.io/badge/platform-macOS%20%7C%20Windows-555">
  <a href="LICENSE"><img alt="MIT license" src="https://img.shields.io/github/license/tranvix0910/vixist?color=555"></a>
</p>

<p align="center">
  <a href="#install">Install</a> ·
  <a href="#background">Background</a> ·
  <a href="#features">Features</a> ·
  <a href="#cli">CLI</a> ·
  <a href="#supported-tools">Supported tools</a> ·
  <a href="docs/USAGE.md">Usage guide</a>
</p>

Vixist is a desktop app and command line tool for macOS and Windows. It finds the packages, caches and build output your dev tools leave behind, shows how much disk each one really uses, and moves what you no longer need to the Trash or Recycle Bin.

```bash
brew install --cask tranvix0910/tap/vixist
```

On Windows, or without Homebrew, see [Install](#install).

<p align="center">
  <img src="assets/media/overview.gif" alt="Scanning in Vixist: the disk map and total fill in, then the usage chart switches to 90 days" width="900">
</p>

## Background

Every `npm install`, `cargo build` and `terraform init` leaves something on disk: `node_modules`, `target/`, `.venv`, `.terraform`. Package managers add caches that grow for years. Most of it can be rebuilt with one command, but it is spread over dozens of hidden folders, and each tool only knows how to clean up after itself.

Deleting by hand means guessing. A `node_modules` folder in a project you left last year is safe to remove. A Docker volume can hold the only copy of a database.

Vixist answers two questions in one place: **what is here, and what can I safely remove?**

## Features

### Clean with a plan, not a guess

Click **Reclaimable** to select every Safe item, then confirm. Before anything is removed, Vixist lists exactly what will go. While it runs, you see the current item, the number of files removed and the space freed.

<p align="center">
  <img src="assets/media/clean.gif" alt="Clicking Reclaimable opens the list of 3,467 safe items; confirming moves 240 GB to the Trash" width="900">
</p>

- Items go to the Trash or Recycle Bin by default. Permanent delete is a separate mode with its own confirmation.
- Vixist only removes paths it found itself, and never items rated Keep.
- When a tool has its own clean command (`npm cache clean`, `brew cleanup`, `uv cache clean`, ...), Vixist runs it first.

### Every project in one list

Vixist scans the folders you choose for project artifacts. Search, sort and filter them, select a range with Shift, and clean them together.

<p align="center">
  <img src="assets/media/projects.gif" alt="Projects list: ticking rows, selecting a range with Shift, then searching for infra and selecting every match" width="900">
</p>

Sizes are real on-disk sizes, with hardlinks counted once. Symlinks and junctions are never followed, and a scan stays on one disk, so network mounts are skipped.

### A safety rating on every item

| Rating | Meaning |
| --- | --- |
| **Safe** | A cache or build output that the tool rebuilds on its own. |
| **Review** | Slow to restore or possibly in use, such as a pnpm store or an installed toolchain. |
| **Keep** | Holds data you cannot get back, such as Docker volumes or folders inside backups. Vixist refuses to clean it. |

Projects you have not touched for 90 days (configurable) are also marked **Stale**.

### Usage over time

The Overview keeps a history of how much space your tools use, from the last 7 days to a year. **Change** shows how much each period grew or shrank, and green marks show each clean. The ring shows which tools take the space; click one to open its items.

<p align="center">
  <img src="assets/media/history.gif" alt="Usage chart switching between 90 days, one year and the Change view, then tools highlighted in the ring" width="900">
</p>

History starts with the first scan after you install or update Vixist.

### A map of where the space goes

The treemap groups every item by tool, with caches and stale projects drawn brighter. Click a group to zoom in, or an item for its details.

<p align="center">
  <img src="assets/media/treemap.gif" alt="Treemap of all tools, zooming into Python and opening the details of one project" width="900">
</p>

### Global packages from every manager

See installed packages and available updates from npm, pnpm, yarn, bun, Cargo, uv, pipx, Homebrew, winget, scoop and Chocolatey, and install, upgrade or uninstall them. Vixist runs each manager's own CLI, shows you the command first and streams its output.

<p align="center">
  <img src="assets/media/packages.gif" alt="Updating eslint: Vixist shows the npm command, then streams its output in the Activity panel" width="900">
</p>

<details>
<summary><strong>Still screenshots</strong></summary>

<p align="center">
  <img src="assets/screenshots/overview.png" alt="Overview: disk map, usage over time, space by tool and the largest items" width="900">
</p>

<p align="center">
  <img src="assets/screenshots/projects.png" alt="Projects: node_modules, target and .venv folders with size, last use and a safety rating" width="900">
</p>

<p align="center">
  <img src="assets/screenshots/caches.png" alt="Global and caches: pnpm, Docker, uv, Homebrew, npm, Cargo and more" width="900">
</p>

<p align="center">
  <img src="assets/screenshots/clean.png" alt="Clean dialog in the light theme: selected items, space to free and delete mode" width="900">
</p>

<p align="center">
  <img src="assets/screenshots/history.png" alt="Disk usage over 90 days next to a ring of space by tool" width="900">
</p>

<p align="center">
  <img src="assets/screenshots/treemap.png" alt="Treemap of disk usage grouped by tool" width="900">
</p>

<p align="center">
  <img src="assets/screenshots/packages.png" alt="Packages: installed npm packages with current and latest version" width="900">
</p>

</details>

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

The `vx` command uses the same core as the app, so both find the same things and share one cache.

<p align="center">
  <img src="assets/media/cli.gif" alt="Terminal: vx scan lists five project folders with size and safety, then vx clean moves two of them to the Trash" width="900">
</p>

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

## How it works

The app and the CLI are thin layers over two Rust crates:

| Part | Role |
| --- | --- |
| `crates/core` | Scanner, on-disk sizing, SQLite cache, usage history, safe clean |
| `crates/providers` | One provider per ecosystem: where its files live and how safe each one is |
| `crates/app` | Desktop app: Tauri 2 with a Svelte and TypeScript frontend |
| `crates/cli` | The `vx` command |

Vixist reads files on disk instead of calling `npm` or `cargo` wherever it can, and scans folders in parallel. A rescan skips folders that have not changed, so it takes seconds, and the last results are there as soon as you reopen the app. The reasoning behind the design is in the [project plan](docs/PLAN.md).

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

Provider logos come from [Simple Icons](https://simpleicons.org) (CC0-1.0). npm, Terraform, Docker, Homebrew and the other names and logos are trademarks of their owners and are shown only to identify each tool. Recordings and screenshots use sample data.
