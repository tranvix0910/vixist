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

### macOS signing and notarization

Signing needs an Apple Developer Program membership and a **Developer ID Application** certificate.

| Secret | Value |
|---|---|
| `APPLE_CERTIFICATE` | Base64 of the exported `.p12` certificate |
| `APPLE_CERTIFICATE_PASSWORD` | Password set when exporting the `.p12` |
| `APPLE_SIGNING_IDENTITY` | Certificate name, e.g. `Developer ID Application: Your Name (TEAMID)` |
| `APPLE_ID` | Apple ID email used for notarization |
| `APPLE_PASSWORD` | App-specific password for that Apple ID (not the account password) |
| `APPLE_TEAM_ID` | 10-character Team ID |

How to create them:

1. In [Certificates, IDs & Profiles](https://developer.apple.com/account/resources/certificates/list), create a **Developer ID Application** certificate from a CSR made with Keychain Access (**Certificate Assistant > Request a Certificate From a Certificate Authority**). Download it and double-click it to install.
2. In Keychain Access, under **My Certificates**, right-click the certificate and choose **Export** as `.p12` with a password. That password is `APPLE_CERTIFICATE_PASSWORD`.
3. Base64-encode the file and paste the output into `APPLE_CERTIFICATE`:
   ```bash
   base64 -i certificate.p12 | pbcopy
   ```
4. Get `APPLE_SIGNING_IDENTITY` from `security find-identity -v -p codesigning` (the quoted name).
5. Create an app-specific password at [account.apple.com](https://account.apple.com) under **Sign-In and Security > App-Specific Passwords** and use it for `APPLE_PASSWORD`.
6. `APPLE_TEAM_ID` is shown under **Membership details** at [developer.apple.com/account](https://developer.apple.com/account).

With all six set, tauri-action imports the certificate into a temporary keychain, signs the app with the hardened runtime, notarizes it with `notarytool` and staples the ticket. If any is missing, the DMG is built unsigned and Gatekeeper warns on first launch (right-click > **Open** to run it anyway).

Check a downloaded build:

```bash
spctl -a -vvv -t install Vixist_*.dmg
xcrun stapler validate Vixist_*.dmg
```

### Windows code signing

Signing needs an Authenticode code signing certificate (OV or EV) from a CA such as DigiCert, Sectigo or SSL.com, exported as a `.pfx` with its private key.

| Secret | Value |
|---|---|
| `WINDOWS_CERTIFICATE` | Base64 of the `.pfx` file |
| `WINDOWS_CERTIFICATE_PASSWORD` | Password of the `.pfx` |

How to create them:

1. Buy the certificate and export it with its private key as `.pfx` with a password (in `certmgr.msc`: **Personal > Certificates**, right-click > **All Tasks > Export**, choose **Yes, export the private key**).
2. Base64-encode it and paste the output into `WINDOWS_CERTIFICATE`:
   ```powershell
   [Convert]::ToBase64String([IO.File]::ReadAllBytes("cert.pfx")) | Set-Clipboard
   ```
3. Put the `.pfx` password in `WINDOWS_CERTIFICATE_PASSWORD`.

When `WINDOWS_CERTIFICATE` is set, the workflow imports it into the runner's `CurrentUser\My` store and passes its thumbprint to Tauri as `bundle.windows.certificateThumbprint` (SHA-256, timestamped by `http://timestamp.digicert.com`). Tauri then signs `vixist-app.exe`, the MSI and the NSIS installer. Without the secret the installers are unsigned and SmartScreen shows "Windows protected your PC" (**More info > Run anyway**).

EV certificates and many newer OV certificates live on a hardware token or a cloud HSM and cannot be exported as `.pfx`. For those, drop the import step and set `bundle.windows.signCommand` in `tauri.conf.json` to the vendor's signing tool (for example Azure Trusted Signing or SSL.com eSigner); see the [Tauri Windows signing guide](https://v2.tauri.app/distribute/sign/windows/).

A new certificate also needs some download reputation before SmartScreen stops warning. EV certificates get reputation right away.

Check a downloaded build in PowerShell:

```powershell
Get-AuthenticodeSignature .\Vixist_*_x64_en-US.msi
```
