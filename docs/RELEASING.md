# Releasing

Releases are automated with [release-please](https://github.com/googleapis/release-please) and [`.github/workflows/release.yml`](../.github/workflows/release.yml).

## How a release happens

1. Commits land on `main` using Conventional Commits. `feat:` bumps the minor version, `fix:` and `perf:` bump the patch version. While the version is 0.x, a breaking change (`feat!:` or a `BREAKING CHANGE:` footer) also bumps the minor version.
2. On every push to `main`, release-please opens or updates a PR titled **chore(main): release X.Y.Z**. The PR updates `CHANGELOG.md` and sets the version in `Cargo.toml`, `crates/app/package.json` and `crates/app/src-tauri/tauri.conf.json`.
3. **Merging that PR ships the release.** release-please tags `vX.Y.Z` and creates the GitHub Release. The workflow then:
   - keeps the release as a draft while it builds;
   - builds the desktop app with [`tauri-action`](https://github.com/tauri-apps/tauri-action):
     - macOS: universal `.dmg` and `.app.tar.gz`
     - Windows: `.msi` and NSIS `-setup.exe`
     - signed updater bundles and `latest.json`
   - builds the `vx` CLI for `aarch64-apple-darwin`, `x86_64-apple-darwin` and `x86_64-pc-windows-msvc`;
   - publishes the release and marks it as latest. Installed apps then update themselves.
   - updates the Homebrew tap [`tranvix0910/homebrew-tap`](https://github.com/tranvix0910/homebrew-tap). [`scripts/homebrew.sh`](../scripts/homebrew.sh) writes `Formula/vx.rb` and `Casks/vixist.rb` with the new version and sha256, `brew style` checks both files, and the job pushes them using the `HOMEBREW_TAP_DEPLOY_KEY` secret, a write deploy key that only works on the tap repo.

macOS builds are ad-hoc signed (`bundle.macOS.signingIdentity: "-"`). On Apple Silicon this replaces the "app is damaged" error with the normal "Open Anyway" prompt. Once the Apple secrets below are set, the Developer ID identity is used instead.

Commits of type `docs`, `chore`, `ci`, `test`, `build` and `refactor` do not trigger a release on their own.

## Rebuilding a release

If a build fails, fix the problem on `main`. Then run **Actions > Release > Run workflow** with the existing tag (for example `v0.2.0`). This rebuilds the assets for that tag and publishes the release again. The rebuild uses the code at the tag, so a fix that needs new code means a new patch release.

## CI on the release PR

PRs that `GITHUB_TOKEN` creates do not trigger other workflows, so CI does not run on the release PR. The release PR only changes version files and the changelog, so this is usually fine. If you want CI there, create a fine-grained token with `contents` and `pull-requests` write access on this repo and save it as the secret `RELEASE_PLEASE_TOKEN`. The workflow uses it automatically.

## Secrets

Add secrets under **Settings > Secrets and variables > Actions > New repository secret**.

### Auto-updater (Tauri update signing)

**Configured.** Both secrets are set and the public key is in `tauri.conf.json`. The maintainer keeps the private key and its password in `~/.tauri/` and must back them up: losing them means installed apps can no longer update.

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
