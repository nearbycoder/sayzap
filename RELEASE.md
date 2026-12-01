# Releasing Sayzap

Installers are built by CI (Windows, Linux) and on a Mac or in CI (macOS), then published as a
GitHub release on the **public** `nearbycoder/sayzap-site` repo, which the website's download
buttons and the in-app update check both read. Until code signing is configured, releases are
marked **pre-release** and the download page explains the OS warnings.

## Artifacts

| File | Built by | Notes |
| --- | --- | --- |
| `Sayzap-macOS-universal.dmg` | `packaging/macos/package.sh` | `.app` for Apple silicon + Intel (macOS 13+), Metal |
| `Sayzap-Windows-x64-Setup.exe` | `packaging/windows/package.ps1` | NSIS, per-user (no admin), registers `sayzap://` |
| `Sayzap-Windows-x64-portable.zip` | same | Keeps data in `SayzapData\` beside the exe |
| `Sayzap-Linux-x86_64.AppImage` | `packaging/linux/package.sh` | glibc 2.35+ (built on Ubuntu 22.04) |
| `Sayzap-Linux-amd64.deb` | same | Installs to `/opt/sayzap`, desktop entry + URL handler |
| `SHA256SUMS.txt`, `update-manifest.json`, `update-manifest.json.sig` | `scripts/release/make-release.py` | The app trusts only the signed manifest |

Windows and Linux ship the Vulkan GPU backend and CPU variants as runtime-loaded ggml modules;
machines without a working Vulkan driver run on the CPU.

## Version bump

1. Set `version` in the workspace `Cargo.toml` (`[workspace.package]`), e.g. `1.0.0-beta.2`.
2. Add an entry to `site/src/data/changelog.json`.
3. Commit, then tag: `git tag v1.0.0-beta.2 && git push origin main v1.0.0-beta.2`.

A `v*` tag runs the full CI matrix (Linux, Windows, macOS) with all smoke tests and uploads the
installers as workflow artifacts (`sayzap-linux`, `sayzap-windows`, `sayzap-macos`).

To save macOS minutes when `main` already passed on Linux and Windows for the release commit, run
the workflow by hand for macOS only instead of tagging (`gh workflow run CI -f platforms=macos`). The same
input reruns a single platform after a platform-specific fix (`-f platforms=linux`).

## Keys and secrets

All of these are set in the private repo (Settings → Secrets and variables → Actions). Nothing
secret is committed; `.dev-secrets/` holds only throwaway development keys and is git-ignored.

| Name | Kind | Used for |
| --- | --- | --- |
| `SAYZAP_LICENSE_PUBLIC_KEY` | variable | Public key compiled into release builds (see PAYMENTS.md). Without it, builds trust only the dev/test key |
| `SAYZAP_UPDATE_PUBLIC_KEY` | variable | Public key for update manifests. Without it, builds trust the dev update key |
| `MACOS_CERT_P12`, `MACOS_CERT_PASSWORD` | secret | "Developer ID Application" certificate (base64 .p12) |
| `MACOS_SIGN_IDENTITY` | secret | e.g. `Developer ID Application: Your Name (TEAMID)` |
| `APPLE_ID`, `APPLE_TEAM_ID`, `APPLE_APP_PASSWORD` | secret | Notarization with `notarytool` (app-specific password) |
| `AZURE_TENANT_ID`, `AZURE_CLIENT_ID`, `AZURE_CLIENT_SECRET`, `AZURE_SIGNING_ENDPOINT`, `AZURE_SIGNING_ACCOUNT`, `AZURE_SIGNING_PROFILE` | secret | Windows signing with Azure Trusted Signing (recommended) |
| `WINDOWS_SIGN_PFX_BASE64`, `WINDOWS_SIGN_PASSWORD` | secret | Alternative: an OV/EV code-signing certificate as a .pfx |
| `SITE_DEPLOY_KEY` | secret | SSH deploy key with write access to `sayzap-site` (the Site workflow publishes with it) |
| `SITE_ORIGIN`, `SITE_BASE`, `PUBLIC_API_BASE` | variable | Site build settings (custom domain, service URL) |

**Update signing key.** Generate once (`cargo run -q -p sayzap-keygen -- keypair`), keep the
seed in a password manager (it signs releases on the release machine; it is not needed in CI),
and set `SAYZAP_UPDATE_PUBLIC_KEY` to its public half. Switching keys strands older builds on
the old key, so do it before the first public release.

## Code signing

**macOS.** With the four Apple secrets present, `package.sh` signs the app and engine with the
hardened runtime (`packaging/macos/entitlements.plist`: microphone), signs the `.dmg`, submits it
to Apple's notary service and staples the ticket. Requires an Apple Developer Program membership.
Without them, the build is ad-hoc signed: Gatekeeper blocks the first launch until the user
chooses **Open Anyway** in System Settings → Privacy & Security (the download page says so).

**Windows.** CI builds and stages the app (`package.ps1 -StageOnly`), signs every `.exe` and
`.dll` in the stage, bundles the zip and installer from the signed files (`-BundleOnly`), then
signs the installer. With the Azure secrets the signing steps use Azure Trusted Signing
(`azure/trusted-signing-action`); with a PFX, `package.ps1` signs with `signtool` (SHA-256,
RFC 3161 timestamp). Unsigned builds trigger SmartScreen
("Windows protected your PC" → More info → Run anyway); the download page explains this.
Reputation builds up over the first signed releases.

**Linux.** Packages aren't signed; `SHA256SUMS.txt` lets users verify downloads. (Optionally
publish a detached GPG signature of `SHA256SUMS.txt`.)

## Publishing a release

1. Wait for the tag's CI run to go green; download its artifacts into one folder:

   ```sh
   gh run download <run-id> --repo nearbycoder/sayzap --dir dist
   mkdir -p release && find dist -type f -name 'Sayzap-*' -exec cp {} release/ \;
   ```

2. Write the checksums and the signed manifest, update the site's download data, and publish:

   ```sh
   scripts/release/make-release.py --version 1.0.0-beta.2 --dir release \
       --update-key /secure/path/update-key.json --notes notes.md --publish
   ```

   This writes `SHA256SUMS.txt`, `update-manifest.json` (+ `.sig`), rewrites
   `site/src/data/release.json` with sizes and hashes, and runs `gh release create` on
   `nearbycoder/sayzap-site` (`--prerelease` unless `--final`).
3. Commit `site/src/data/release.json` and the changelog and push to `main`; the Site workflow
   rebuilds the site and publishes it to the `sayzap-site` repo, whose Pages workflow deploys it.
4. Smoke-check: the download page links resolve, an older build sees the update (About →
   Check for updates), and the checksums match. `cargo run -p sayzap-core --example
   verify_manifest -- release/update-manifest.json` checks the signature with the key compiled
   into that build (use the release build's `SAYZAP_UPDATE_PUBLIC_KEY`), and
   `cargo test -p sayzap-core published_release -- --ignored` checks the published release.

Drop the pre-release flag (`--final`) once installers are signed and notarized.

## CI notes

- Every push: quick core tests on Linux. `main` and tags: full Linux and Windows jobs. macOS: tags
  and manual runs (`workflow_dispatch`, input `macos`), since day-to-day macOS builds happen
  locally and macOS minutes cost 10×.
- Smoke tests on the packaged builds: the engine transcribes synthesized speech with the Whisper
  base model (checksum-verified download), the real views render headlessly (lavapipe on Linux,
  WARP on Windows), text is typed into a real xterm under Xvfb (XTest) and into a Win32 EDIT
  control (SendInput and paste), and the Windows installer installs, registers `sayzap://` and
  uninstalls silently.
- Caches: cargo (`Swatinem/rust-cache`), the Vulkan SDK, stripe-mock. Concurrency cancels
  superseded runs.
