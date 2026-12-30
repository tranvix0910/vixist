# Changelog

## [0.5.0](https://github.com/tranvix0910/vixist/compare/v0.4.1...v0.5.0) (2026-12-30)


### Features

* **app:** disk map on the Overview (Closes [#75](https://github.com/tranvix0910/vixist/issues/75)) ([9edf96c](https://github.com/tranvix0910/vixist/commit/9edf96cdbba399e1711db5a0d8f08f6b6b60f4ab))
* **app:** pixel checkboxes and safety labels (Closes [#74](https://github.com/tranvix0910/vixist/issues/74)) ([94668b8](https://github.com/tranvix0910/vixist/commit/94668b80a4e09ab719db8742edf781984fb89c3d))
* **app:** pixel icon set across the app (Closes [#71](https://github.com/tranvix0910/vixist/issues/71)) ([1b345f1](https://github.com/tranvix0910/vixist/commit/1b345f1d8c01d732141e0575be43e1475084b49d))
* **app:** pixel illustrations for empty and finished states (Closes [#73](https://github.com/tranvix0910/vixist/issues/73)) ([0d2c716](https://github.com/tranvix0910/vixist/commit/0d2c71659b6a2047920332d24b9ee84253c9c0eb))
* **app:** pixel meters and loader (Closes [#72](https://github.com/tranvix0910/vixist/issues/72)) ([6b1b637](https://github.com/tranvix0910/vixist/commit/6b1b637768ed1d682d7af9867910b6cf0479ea09))


### Bug fixes

* **app:** keep the row checkbox in step with the selection ([7859a10](https://github.com/tranvix0910/vixist/commit/7859a10c47611870cf4aef589ba12e6320736e94))

## [0.4.1](https://github.com/tranvix0910/vixist/compare/v0.4.0...v0.4.1) (2026-12-22)


### Bug fixes

* **app:** readable sidebar with a forced theme and a clean empty history chart ([d6927d2](https://github.com/tranvix0910/vixist/commit/d6927d2ac4bfec93a00de9b67f67ec7b4c5d15e2))

## [0.4.0](https://github.com/tranvix0910/vixist/compare/v0.3.2...v0.4.0) (2026-12-21)


### Features

* **app:** add a pixel chart renderer with ordered dithering (Closes [#64](https://github.com/tranvix0910/vixist/issues/64)) ([3307df3](https://github.com/tranvix0910/vixist/commit/3307df33b593fd1c1edb55a6649cc4a54d4bf187))
* **app:** add the pixel disk usage history chart (Closes [#65](https://github.com/tranvix0910/vixist/issues/65)) ([767129a](https://github.com/tranvix0910/vixist/commit/767129acad107d192dc43031d7651fdb0313c936))
* **app:** add the pixel space-by-tool donut (Closes [#66](https://github.com/tranvix0910/vixist/issues/66)) ([aa82309](https://github.com/tranvix0910/vixist/commit/aa82309fe6645c86e313348234beddd8a94d9a10))
* **app:** load usage history in the store, with a sample year in the mock (Closes [#63](https://github.com/tranvix0910/vixist/issues/63)) ([b558c1c](https://github.com/tranvix0910/vixist/commit/b558c1c2ba3b264c4a49bd427e8eb18f859d39da))
* **app:** record usage snapshots after scans, listings and cleans (Closes [#62](https://github.com/tranvix0910/vixist/issues/62)) ([3477acb](https://github.com/tranvix0910/vixist/commit/3477acb086b292a07889620f9f3451c3f79b2992))
* **app:** show usage history and space by tool on the Overview (Closes [#67](https://github.com/tranvix0910/vixist/issues/67)) ([0ed957d](https://github.com/tranvix0910/vixist/commit/0ed957d85fa3214df4a91a66b6811b8e6b8151f0))
* **core:** store hourly usage snapshots and a clean log (Closes [#61](https://github.com/tranvix0910/vixist/issues/61)) ([6025c39](https://github.com/tranvix0910/vixist/commit/6025c39ac3da73c588d90c5c9c0ba109a4c1f053))


### Bug fixes

* **app:** draw one bucket per column and refresh the README screenshots (Closes [#68](https://github.com/tranvix0910/vixist/issues/68)) ([feeec9a](https://github.com/tranvix0910/vixist/commit/feeec9a4a15661c714cbc819a3a01e2be79e0092))

## [0.3.2](https://github.com/tranvix0910/vixist/compare/v0.3.1...v0.3.2) (2026-12-20)


### Bug fixes

* **core:** do not fail opening the cache while another connection sets WAL ([d9dc80c](https://github.com/tranvix0910/vixist/commit/d9dc80c4cb604f3685cb1a532e412a14974449dc))
* **core:** migrate the cache schema in one locked transaction ([64333c6](https://github.com/tranvix0910/vixist/commit/64333c6d90b823019dfb3f412e09b0ab5f79f840))

## [0.3.1](https://github.com/tranvix0910/vixist/compare/v0.3.0...v0.3.1) (2026-12-20)


### Bug fixes

* **app:** stop the clean timer when it finishes and center the dialog ([6eabf9a](https://github.com/tranvix0910/vixist/commit/6eabf9a959fcff07d5f1ad69d712919bd0050cab))

## [0.3.0](https://github.com/tranvix0910/vixist/compare/v0.2.0...v0.3.0) (2026-12-18)


### Features

* **app:** show live clean progress and the number of files removed ([e43abc4](https://github.com/tranvix0910/vixist/commit/e43abc42c75d70354e7ab11eb1de0225fb5eeb30))


### Bug fixes

* **core:** count what a partial delete freed and explain directory-not-empty ([cd89ec0](https://github.com/tranvix0910/vixist/commit/cd89ec0476749b10965c8ea10a242d32f54935ed))

## [0.2.0](https://github.com/tranvix0910/vixist/compare/v0.1.0...v0.2.0) (2026-12-17)


### Features

* **app:** safety status, filters, grouping and one-click reclaim (Closes [#55](https://github.com/tranvix0910/vixist/issues/55)) ([e504b82](https://github.com/tranvix0910/vixist/commit/e504b8239fb9ea24becda34444f5d778135e8085))
* **core:** rate every artifact safe, review or keep (Closes [#54](https://github.com/tranvix0910/vixist/issues/54)) ([f3ca9b5](https://github.com/tranvix0910/vixist/commit/f3ca9b5570ea181e141c4d3c308eb46152c1c0e7))
* **providers:** add Chocolatey package management with UAC elevation (Closes [#45](https://github.com/tranvix0910/vixist/issues/45)) ([2489ac8](https://github.com/tranvix0910/vixist/commit/2489ac89552531a4a504eaf672b02de537fe942b))
* **providers:** add winget and scoop package management (Closes [#46](https://github.com/tranvix0910/vixist/issues/46)) ([ed3a03b](https://github.com/tranvix0910/vixist/commit/ed3a03b0c12e5669faffd319392c4f66db199ca4))


### Bug fixes

* **app:** enable the windows-sys feature that ShellExecuteExW needs ([1281db4](https://github.com/tranvix0910/vixist/commit/1281db48dd32962fddfe8aa5bd86fc563aa838ce)), closes [#45](https://github.com/tranvix0910/vixist/issues/45)
* **app:** install casks from Discover and surface package list errors ([2538d7c](https://github.com/tranvix0910/vixist/commit/2538d7cc280b0a965276050a114262dd0a5c3b2f)), closes [#49](https://github.com/tranvix0910/vixist/issues/49)
* **app:** keep global packages and caches across restarts ([8dfaea5](https://github.com/tranvix0910/vixist/commit/8dfaea52b25ea2bd769cdc809631849d627a3d3f))
* **cli,app:** run Chocolatey through UAC and harden the elevated side ([a289bd1](https://github.com/tranvix0910/vixist/commit/a289bd18b5278624824de13aa3ea02417666633b))
* **cli:** print plain values in vx outdated ([28079e2](https://github.com/tranvix0910/vixist/commit/28079e209105390eba5049fb7df066ec81c24eb6)), closes [#51](https://github.com/tranvix0910/vixist/issues/51)
* **core,providers:** Windows clean failures from cargo paths, Chocolatey and locked folders ([96229b4](https://github.com/tranvix0910/vixist/commit/96229b46d7136a7233d5a63b53d5e868e8af2568))
* **core:** silence unused bundle-id leftover keys on Windows ([e6175e7](https://github.com/tranvix0910/vixist/commit/e6175e75d394659192b3757b00005061b96d832e))
* integrate pm-ui with the package Tauri commands ([6427c3a](https://github.com/tranvix0910/vixist/commit/6427c3a83491ea24484fd0f099b737ec876124ec))
* **providers:** use a unique npm write-probe name per call ([9935c6b](https://github.com/tranvix0910/vixist/commit/9935c6bdff9f81aa1b027bf0a6ee9ab5701b5672)), closes [#43](https://github.com/tranvix0910/vixist/issues/43)
* **providers:** validate local-file names, tap names, casks and Windows spawning ([36a9a30](https://github.com/tranvix0910/vixist/commit/36a9a305264e2ddc1a2e668a1126e2262f5dda2f))


### Performance

* **core:** reuse cached artifact sizes and stay on one filesystem (Closes [#17](https://github.com/tranvix0910/vixist/issues/17)) ([7c34e63](https://github.com/tranvix0910/vixist/commit/7c34e633c4fa54727962acc771016167c64c68d9))
* **core:** size directories without per-file handles on Windows ([98bf4ad](https://github.com/tranvix0910/vixist/commit/98bf4add45d2cb93096798acd123bc4985cff438)), closes [#6](https://github.com/tranvix0910/vixist/issues/6)

## 0.1.0 (2026-12-17)


### Features

* **app:** add settings screen ([c38d44e](https://github.com/tranvix0910/vixist/commit/c38d44ed5c36ad795de65863950072c32a8207bc)), closes [#27](https://github.com/tranvix0910/vixist/issues/27)
* **app:** add sortable, filterable project and global lists ([db577ee](https://github.com/tranvix0910/vixist/commit/db577eec10f19aebfeb50ca6dfe18ec1a53a298e)), closes [#24](https://github.com/tranvix0910/vixist/issues/24)
* **app:** add squarified disk usage treemap ([cb1fc65](https://github.com/tranvix0910/vixist/commit/cb1fc65fdaf807bf4ded772efb1dcf2923ba0d03)), closes [#25](https://github.com/tranvix0910/vixist/issues/25)
* **app:** build clean flow with preview, confirm and result summary ([5060a9f](https://github.com/tranvix0910/vixist/commit/5060a9fd24a8cd06f8b58d8e2f48626b9c1eeec7)), closes [#26](https://github.com/tranvix0910/vixist/issues/26)
* **app:** build overview dashboard with live scan progress ([810313c](https://github.com/tranvix0910/vixist/commit/810313c2553a750e8317122187f5e7ead762ed7a)), closes [#23](https://github.com/tranvix0910/vixist/issues/23)
* **app:** expose core through Tauri commands and events ([c375b88](https://github.com/tranvix0910/vixist/commit/c375b884a4f73af4f1ae942cb4d31195e0bb37be)), closes [#22](https://github.com/tranvix0910/vixist/issues/22)
* **app:** liquid glass design tokens and components ([688c706](https://github.com/tranvix0910/vixist/commit/688c7066d6f64cbc4801f3993d00eaa652a23f19))
* **app:** macOS window chrome with native sidebar vibrancy ([0dbeb2d](https://github.com/tranvix0910/vixist/commit/0dbeb2d19051cb39ea4e659915a9ac628537e823))
* **app:** redesign views ([2a4ce65](https://github.com/tranvix0910/vixist/commit/2a4ce654f051292e63f2a466c9918fe59aed40a5))
* **app:** scaffold Tauri 2 app with Svelte and TypeScript ([c1cf8ed](https://github.com/tranvix0910/vixist/commit/c1cf8eda284b87f73a140ec28adb1af9f6f0c8ac)), closes [#21](https://github.com/tranvix0910/vixist/issues/21)
* **app:** show macOS Full Disk Access banner ([9c2ec44](https://github.com/tranvix0910/vixist/commit/9c2ec44ef3664a58ea61586053ff0c9f8c7afbc5)), closes [#34](https://github.com/tranvix0910/vixist/issues/34)
* **brand:** add stacked V logo and app icon ([9432eb4](https://github.com/tranvix0910/vixist/commit/9432eb44a5b74535733238f04a0d36c6a4dfbb6c)), closes [#31](https://github.com/tranvix0910/vixist/issues/31)
* **cli:** add vx list and vx clean commands ([203d422](https://github.com/tranvix0910/vixist/commit/203d422c9cea4bf42f2bcceabd3177b9053a09df)), closes [#19](https://github.com/tranvix0910/vixist/issues/19)
* **cli:** add vx scan command ([2622528](https://github.com/tranvix0910/vixist/commit/2622528973eceae4e303c402bb8601c1836ed030)), closes [#11](https://github.com/tranvix0910/vixist/issues/11)
* **cli:** add vx skeleton with scan, list and clean subcommands ([adb56d4](https://github.com/tranvix0910/vixist/commit/adb56d4b6d9968dfac41751864dff37536618edb)), closes [#11](https://github.com/tranvix0910/vixist/issues/11)
* **core:** add domain model, Provider trait and module contracts ([3dbd60a](https://github.com/tranvix0910/vixist/commit/3dbd60adf06ff779246e5b587f11f0aa6c42f8cb)), closes [#4](https://github.com/tranvix0910/vixist/issues/4)
* **core:** add PackageManager trait and operation model ([71af518](https://github.com/tranvix0910/vixist/commit/71af5187be59419efaf2a566f95684bf9e6d1420)), closes [#40](https://github.com/tranvix0910/vixist/issues/40)
* **core:** add SQLite scan cache with per-dir mtime freshness ([c0074af](https://github.com/tranvix0910/vixist/commit/c0074af218f3876c59b323ef176bed04c610a321)), closes [#17](https://github.com/tranvix0910/vixist/issues/17)
* **core:** compute on-disk size with hardlink dedup ([6336d9c](https://github.com/tranvix0910/vixist/commit/6336d9c98fc97cefd1e1e374de3ba3c6b191f3ad)), closes [#6](https://github.com/tranvix0910/vixist/issues/6)
* **core:** detect stale projects from root mtimes and git reflog ([19e0a01](https://github.com/tranvix0910/vixist/commit/19e0a0115da49eef5de7dcda1ba7ba2526bad6e9)), closes [#20](https://github.com/tranvix0910/vixist/issues/20)
* **core:** implement parallel directory walker ([18bf387](https://github.com/tranvix0910/vixist/commit/18bf3870458e8360edc1a2382b5229e1616c4065)), closes [#5](https://github.com/tranvix0910/vixist/issues/5)
* **core:** implement safe clean engine ([57a5d3c](https://github.com/tranvix0910/vixist/commit/57a5d3c94e8f49e326f445e0c19f4a67beb5e48d)), closes [#18](https://github.com/tranvix0910/vixist/issues/18)
* **providers:** add Cargo and rustup provider ([92e1f36](https://github.com/tranvix0910/vixist/commit/92e1f36b8ba5832742d766467d5bface808fe07e)), closes [#15](https://github.com/tranvix0910/vixist/issues/15)
* **providers:** add Docker provider (Closes [#28](https://github.com/tranvix0910/vixist/issues/28)) ([3b4296f](https://github.com/tranvix0910/vixist/commit/3b4296f1c8a57d081d24aec218ba3a6b3e0c5ecf))
* **providers:** add Go module and build cache provider (Closes [#29](https://github.com/tranvix0910/vixist/issues/29)) ([3c50e03](https://github.com/tranvix0910/vixist/commit/3c50e03e7d1f8e792efab060fff9645bea768920))
* **providers:** add Homebrew provider (Closes [#35](https://github.com/tranvix0910/vixist/issues/35)) ([c8dd4c9](https://github.com/tranvix0910/vixist/commit/c8dd4c94f8a5877c6c9ae4f48ca3c0a9cb24086a))
* **providers:** add Java provider for Maven and Gradle (Closes [#30](https://github.com/tranvix0910/vixist/issues/30)) ([150e006](https://github.com/tranvix0910/vixist/commit/150e006e88d674a6b4516bd58adf94bc6226f277))
* **providers:** add pip and uv cache provider ([7962753](https://github.com/tranvix0910/vixist/commit/79627536717e8c47351759663633c670a87097a6)), closes [#16](https://github.com/tranvix0910/vixist/issues/16)
* **providers:** add provider stubs and registry ([81ff137](https://github.com/tranvix0910/vixist/commit/81ff137bc4a68f1c45164c8620ad088ef3643f6f)), closes [#4](https://github.com/tranvix0910/vixist/issues/4)
* **providers:** add Python project detection ([4a2b97a](https://github.com/tranvix0910/vixist/commit/4a2b97aa6ff5c1f65305e77852d24efd2bb7a2c1)), closes [#10](https://github.com/tranvix0910/vixist/issues/10)
* **providers:** add Rust project detection ([a157a15](https://github.com/tranvix0910/vixist/commit/a157a15844a6f07a39364c5a3cb9167d70edc9c7)), closes [#9](https://github.com/tranvix0910/vixist/issues/9)
* **providers:** add Terraform plugin cache provider ([37a1630](https://github.com/tranvix0910/vixist/commit/37a163057dd58b4a74beca55e0653575a37ae069)), closes [#14](https://github.com/tranvix0910/vixist/issues/14)
* **providers:** add Terraform project detection ([50e35ca](https://github.com/tranvix0910/vixist/commit/50e35cafdfd1b318a26822f3103c609fda04360f)), closes [#8](https://github.com/tranvix0910/vixist/issues/8)
* **providers:** add winget, scoop and Chocolatey providers (Closes [#36](https://github.com/tranvix0910/vixist/issues/36)) ([950b8f1](https://github.com/tranvix0910/vixist/commit/950b8f18c04abe115fff41ed8262d9a615be0a05))
* **providers:** add Xcode and CocoaPods provider (Closes [#37](https://github.com/tranvix0910/vixist/issues/37)) ([30753f7](https://github.com/tranvix0910/vixist/commit/30753f71a8939faa731e47e51efebf964a525bd1))
* **providers:** detect npm, pnpm, yarn and bun projects ([76aa93f](https://github.com/tranvix0910/vixist/commit/76aa93f9801f905b26deae7ab30aea07bb4ae88c)), closes [#7](https://github.com/tranvix0910/vixist/issues/7)
* **providers:** list npm global packages and cache ([909d45e](https://github.com/tranvix0910/vixist/commit/909d45ec7276322be06af721f5694235e8f2275c)), closes [#12](https://github.com/tranvix0910/vixist/issues/12)
* **providers:** report pnpm store, yarn and bun caches ([3de3974](https://github.com/tranvix0910/vixist/commit/3de3974b9906ec541413c631c1a4eac77ef865aa)), closes [#13](https://github.com/tranvix0910/vixist/issues/13)
* **release:** ad-hoc sign macOS builds and publish to Homebrew tap ([f0b7a8d](https://github.com/tranvix0910/vixist/commit/f0b7a8d766c01a8bca01418450b356a3a8ec54b2))


### Bug fixes

* **app:** faster clean preview, independent startup loads, a11y fixes ([e96c366](https://github.com/tranvix0910/vixist/commit/e96c3665de64fd26565931069931b85617708ad9))
* **core:** never bypass native uninstall and re-check artifacts before clean ([3b40a31](https://github.com/tranvix0910/vixist/commit/3b40a31d21e2d04eec4c9cb2985cbd4421dbea30))
* **core:** skip provider caches in scans and keep cache results of other roots ([da921da](https://github.com/tranvix0910/vixist/commit/da921dac71549630d1ded4c86482734b6ab05a41))
* **core:** split default ignore paths per OS ([f162bb8](https://github.com/tranvix0910/vixist/commit/f162bb806c8b8f17921790dc74e35836c36b4c55))
* integrate app-frontend ([059b20c](https://github.com/tranvix0910/vixist/commit/059b20c15fe7f1c9cad2517c35041667625c5a7b))
* integrate cli-tauri ([9e644ee](https://github.com/tranvix0910/vixist/commit/9e644ee7cade3679e9b3b30a4e68825dde6d2671))
* **providers:** one Docker artifact per image, stricter Maven output, Yarn berry paths ([e214dd3](https://github.com/tranvix0910/vixist/commit/e214dd3b836cda379990cca99059d98071740d14))


### Chores

* release the first version as 0.1.0 ([06901a4](https://github.com/tranvix0910/vixist/commit/06901a4553252eb963def1012d03bbff8b3e4ebd))
