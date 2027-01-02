# Tasks

Task tracking for Vixist. Each task links to a GitHub issue. See [docs/PLAN.md](docs/PLAN.md) for the full plan.

**Workflow:** when a task is done, tick it here and commit in the same commit as the work, using Conventional Commits with `Closes #N`. One commit per task.

## M0: Foundation

- [x] [#1](https://github.com/tranvix0910/vixist/issues/1) Set up Cargo workspace
- [x] [#2](https://github.com/tranvix0910/vixist/issues/2) Add rustfmt and clippy config
- [x] [#3](https://github.com/tranvix0910/vixist/issues/3) Set up GitHub Actions CI for macOS and Windows
- [x] [#4](https://github.com/tranvix0910/vixist/issues/4) Define core domain model and Provider trait

## M1: Core scanner + CLI

- [x] [#5](https://github.com/tranvix0910/vixist/issues/5) Implement parallel directory walker
- [x] [#6](https://github.com/tranvix0910/vixist/issues/6) Implement on-disk size calculation with hardlink dedup
- [x] [#7](https://github.com/tranvix0910/vixist/issues/7) Add npm / pnpm / yarn / bun project detection
- [x] [#8](https://github.com/tranvix0910/vixist/issues/8) Add Terraform project detection
- [x] [#9](https://github.com/tranvix0910/vixist/issues/9) Add Rust project detection
- [x] [#10](https://github.com/tranvix0910/vixist/issues/10) Add Python project detection
- [x] [#11](https://github.com/tranvix0910/vixist/issues/11) Add `vx scan` command

## M2: Global providers + cache

- [x] [#12](https://github.com/tranvix0910/vixist/issues/12) Add npm global packages and cache provider
- [x] [#13](https://github.com/tranvix0910/vixist/issues/13) Add pnpm, yarn and bun store/cache providers
- [x] [#14](https://github.com/tranvix0910/vixist/issues/14) Add Terraform plugin cache provider
- [x] [#15](https://github.com/tranvix0910/vixist/issues/15) Add Cargo and rustup provider
- [x] [#16](https://github.com/tranvix0910/vixist/issues/16) Add pip and uv cache provider
- [x] [#17](https://github.com/tranvix0910/vixist/issues/17) Add SQLite scan cache with incremental rescan
- [x] [#18](https://github.com/tranvix0910/vixist/issues/18) Implement safe clean engine
- [x] [#19](https://github.com/tranvix0910/vixist/issues/19) Add `vx list` and `vx clean` commands
- [x] [#20](https://github.com/tranvix0910/vixist/issues/20) Detect stale projects

## M3: Desktop app

- [x] [#21](https://github.com/tranvix0910/vixist/issues/21) Scaffold Tauri 2 app with Svelte + TypeScript
- [x] [#22](https://github.com/tranvix0910/vixist/issues/22) Expose core through Tauri commands and events
- [x] [#23](https://github.com/tranvix0910/vixist/issues/23) Build overview dashboard
- [x] [#24](https://github.com/tranvix0910/vixist/issues/24) Build provider and project list views
- [x] [#25](https://github.com/tranvix0910/vixist/issues/25) Add disk usage treemap
- [x] [#26](https://github.com/tranvix0910/vixist/issues/26) Build clean flow
- [x] [#27](https://github.com/tranvix0910/vixist/issues/27) Add settings screen
- [x] [#34](https://github.com/tranvix0910/vixist/issues/34) Handle macOS Full Disk Access

## M4: More ecosystems

- [x] [#35](https://github.com/tranvix0910/vixist/issues/35) Add Homebrew provider
- [x] [#36](https://github.com/tranvix0910/vixist/issues/36) Add winget, scoop and Chocolatey providers
- [x] [#28](https://github.com/tranvix0910/vixist/issues/28) Add Docker provider
- [x] [#29](https://github.com/tranvix0910/vixist/issues/29) Add Go module cache provider
- [x] [#30](https://github.com/tranvix0910/vixist/issues/30) Add Java provider (Maven and Gradle)
- [x] [#37](https://github.com/tranvix0910/vixist/issues/37) Add Xcode and CocoaPods provider

## M5: Release

- [x] [#31](https://github.com/tranvix0910/vixist/issues/31) Design app icon and branding
- [ ] [#38](https://github.com/tranvix0910/vixist/issues/38) Set up macOS signing and notarization
- [ ] [#39](https://github.com/tranvix0910/vixist/issues/39) Set up Windows code signing and MSI
- [ ] [#32](https://github.com/tranvix0910/vixist/issues/32) Set up release pipeline and auto-update
- [x] [#33](https://github.com/tranvix0910/vixist/issues/33) Write user docs and contributing guide

## M6: Package management

- [x] [#40](https://github.com/tranvix0910/vixist/issues/40) PackageManager trait and operation model
- [x] [#41](https://github.com/tranvix0910/vixist/issues/41) Operation job runner with streaming output and history
- [x] [#42](https://github.com/tranvix0910/vixist/issues/42) Package name validation and protected packages
- [x] [#43](https://github.com/tranvix0910/vixist/issues/43) npm global package management
- [x] [#44](https://github.com/tranvix0910/vixist/issues/44) Homebrew package management
- [x] [#45](https://github.com/tranvix0910/vixist/issues/45) Chocolatey package management with UAC elevation
- [x] [#46](https://github.com/tranvix0910/vixist/issues/46) winget and scoop package management
- [x] [#47](https://github.com/tranvix0910/vixist/issues/47) pnpm, yarn, bun, cargo, uv and pipx management
- [x] [#48](https://github.com/tranvix0910/vixist/issues/48) Tauri commands for package operations
- [ ] [#49](https://github.com/tranvix0910/vixist/issues/49) Packages view: installed, updates and discover
- [x] [#50](https://github.com/tranvix0910/vixist/issues/50) Activity panel with live log and history
- [x] [#51](https://github.com/tranvix0910/vixist/issues/51) `vx install`, `vx uninstall`, `vx outdated`, `vx upgrade` commands
- [x] [#52](https://github.com/tranvix0910/vixist/issues/52) Leftover app data cleanup after uninstall
- [x] [#79](https://github.com/tranvix0910/vixist/issues/79) Find npm global packages of the Node in use (nvm, fnm)

## M7: Cleanup guidance

- [x] [#54](https://github.com/tranvix0910/vixist/issues/54) Safety rating for every artifact
- [x] [#55](https://github.com/tranvix0910/vixist/issues/55) Safety filter, minimum size and grouped list

## M8: Usage history

Plan: [docs/plans/usage-history.md](docs/plans/usage-history.md)

- [x] [#61](https://github.com/tranvix0910/vixist/issues/61) History tables and queries in core
- [x] [#62](https://github.com/tranvix0910/vixist/issues/62) Record usage snapshots from the app and the CLI
- [x] [#63](https://github.com/tranvix0910/vixist/issues/63) Frontend history data and mock
- [x] [#64](https://github.com/tranvix0910/vixist/issues/64) Pixel renderer for charts
- [x] [#65](https://github.com/tranvix0910/vixist/issues/65) PixelHistory chart on the Overview
- [x] [#66](https://github.com/tranvix0910/vixist/issues/66) PixelDonut of space by tool
- [x] [#67](https://github.com/tranvix0910/vixist/issues/67) Overview layout with the history panels
- [x] [#68](https://github.com/tranvix0910/vixist/issues/68) Polish and verify the usage history

## M9: Pixel UI

- [x] [#71](https://github.com/tranvix0910/vixist/issues/71) Pixel icon set across the app
- [x] [#72](https://github.com/tranvix0910/vixist/issues/72) Pixel meters and loader
- [x] [#73](https://github.com/tranvix0910/vixist/issues/73) Pixel illustrations for empty and finished states
- [x] [#74](https://github.com/tranvix0910/vixist/issues/74) Pixel checkboxes and safety labels
- [x] [#75](https://github.com/tranvix0910/vixist/issues/75) Disk map on the Overview
