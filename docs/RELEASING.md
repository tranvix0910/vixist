# Releasing

Releases are built by [`.github/workflows/release.yml`](../.github/workflows/release.yml) when a `v*` tag is pushed. The workflow:

1. Creates a **draft** GitHub Release for the tag, with generated notes.
2. Builds the desktop app with [`tauri-action`](https://github.com/tauri-apps/tauri-action) and uploads the installers:
   - macOS: universal (Apple Silicon + Intel) `.dmg` and `.app.tar.gz`.
   - Windows: `.msi` and NSIS `-setup.exe`.
   - `latest.json` for the auto-updater (only when the updater key is set).
3. Builds the `vx` CLI and uploads `vx-<tag>-aarch64-apple-darwin.tar.gz`, `vx-<tag>-x86_64-apple-darwin.tar.gz` and `vx-<tag>-x86_64-pc-windows-msvc.zip`.

Every secret is optional. A missing secret skips that signing step, so the build still produces unsigned installers.

## Cutting a release

1. Bump the version in **both** places, keeping them equal:
   - `Cargo.toml`: `[workspace.package] version`
   - `crates/app/src-tauri/tauri.conf.json`: `version`
   - (optional) `crates/app/package.json`: `version`
2. Run the checks locally (`cargo fmt --all --check`, `cargo clippy --workspace --all-targets -- -D warnings`, `cargo test --workspace`) and commit: `chore: release v0.2.0`.
3. Tag and push:
   ```bash
   git tag v0.2.0
   git push origin main v0.2.0
   ```
4. Wait for the **Release** workflow to finish. Open the draft release, check that every asset is there, edit the notes and click **Publish**.

The updater endpoint uses `releases/latest/download/latest.json`, so installed apps only see a release once it is published (drafts and pre-releases are ignored).

To redo a failed release, delete the draft release and the tag (`git push --delete origin v0.2.0`), fix the problem, and tag again.

## Secrets

Add secrets under **Settings > Secrets and variables > Actions > New repository secret**.

### Auto-updater (Tauri update signing)

| Secret | Value |
|---|---|
| `TAURI_SIGNING_PRIVATE_KEY` | Contents of the private key file |
| `TAURI_SIGNING_PRIVATE_KEY_PASSWORD` | Its password (leave unset if the key has none) |

Create the key pair once and keep the private key safe. Losing it means installed apps can no longer update.

```bash
cd crates/app
npx tauri signer generate -w ~/.tauri/vixist.key
```

Then:

1. Put the contents of `~/.tauri/vixist.key` in `TAURI_SIGNING_PRIVATE_KEY`, and its password in `TAURI_SIGNING_PRIVATE_KEY_PASSWORD`.
2. Replace `REPLACE_WITH_TAURI_UPDATER_PUBLIC_KEY` in `crates/app/src-tauri/tauri.conf.json` (`plugins.updater.pubkey`) with the contents of `~/.tauri/vixist.key.pub`, and commit.

When `TAURI_SIGNING_PRIVATE_KEY` is set, the workflow turns on `bundle.createUpdaterArtifacts` and tauri-action uploads signed update bundles plus `latest.json`. Without it, the release has installers but no `latest.json`, so the updater finds nothing.

### How the updater behaves

- Release builds check `https://github.com/tranvix0910/vixist/releases/latest/download/latest.json` at startup. If a newer version is there, they download it, verify its signature against `pubkey`, install it and restart. On Windows the installer runs in passive mode (progress bar, no prompts).
- Debug builds (`npm run tauri dev`) never check.
- With the placeholder `pubkey`, the check runs but signature verification fails, so nothing gets installed. Local builds work normally.

To test an update end to end: install release N, publish release N+1 with the updater key set, then start the installed app N. It should restart as N+1.
