# Releasing Sayzap

Installers are built automatically on free GitHub-hosted runners (macOS, Windows, and Linux) and
published as normal GitHub Releases on **`nearbycoder/sayzap`**. Stable asset filenames mean
`https://github.com/nearbycoder/sayzap/releases/latest/download/<file>` always serves the newest
build.

## Artifacts

| File | Built by | Notes |
| --- | --- | --- |
| `Sayzap-macOS-universal.dmg` | `packaging/macos/package.sh` | `.app` for Apple silicon + Intel (macOS 13+), Metal |
| `Sayzap-Windows-x64-Setup.exe` | `packaging/windows/package.ps1` | NSIS, per-user (no admin) |
| `Sayzap-Windows-x64-portable.zip` | same | Keeps data in `SayzapData\` beside the exe |
| `Sayzap-Linux-x86_64.AppImage` | `packaging/linux/package.sh` | glibc 2.35+ (built on Ubuntu 22.04) |
| `Sayzap-Linux-amd64.deb` | same | Installs to `/opt/sayzap`, desktop entry |
| `SHA256SUMS.txt`, `update-manifest.json`, `update-manifest.json.sig` | `scripts/release/make-release.py` | Signed Ed25519 manifest verified by the in-app updater |

Windows and Linux ship the Vulkan GPU backend and CPU variants as runtime-loaded `ggml` modules;
machines without a working Vulkan driver run on the CPU.

## Cutting a release

1. Bump `version` in the workspace `Cargo.toml` (`[workspace.package]`), e.g. `1.0.1`.
2. Update `CHANGELOG.md`, `site/src/data/changelog.json`, and add `packaging/release-notes/<version>.md`.
3. Commit and push to `main`, then push a version tag:

   ```sh
   git tag v1.0.1 && git push origin v1.0.1
   ```

4. The CI workflow runs the full macOS, Windows, and Linux build, test, packaging, and smoke-test
   matrix. On `v*` tags, the `release` job collects all five installers, generates `SHA256SUMS.txt`
   and `update-manifest.json`, signs the manifest using the `SAYZAP_UPDATE_SIGNING_KEY` secret, and
   publishes a normal GitHub Release on `nearbycoder/sayzap`.
5. Update `site/src/data/release.json` with the published sizes and SHA-256 hashes (or run
   `scripts/release/make-release.py --version <ver> --dir <dir> --update-key <key> --site-only`) and
   push to `main` so the Site workflow refreshes GitHub Pages.

## Keys and secrets

Configured in `nearbycoder/sayzap` (Settings → Secrets and variables → Actions). Never expose
secrets to workflows triggered by pull requests from forks (never use `pull_request_target`).

| Name | Kind | Used for |
| --- | --- | --- |
| `SAYZAP_UPDATE_SIGNING_KEY` | secret | Ed25519 signing seed (64 hex chars) used by the tag `release` job to sign `update-manifest.json.sig` |
| `SAYZAP_UPDATE_PUBLIC_KEY` | variable (optional) | Overrides the compiled-in update verification public key (`crates/sayzap-core/src/updates.rs`) |
| `MACOS_CERT_P12`, `MACOS_CERT_PASSWORD` | secret | "Developer ID Application" certificate (base64 `.p12`) |
| `MACOS_SIGN_IDENTITY` | secret | e.g. `Developer ID Application: Your Name (TEAMID)` |
| `APPLE_ID`, `APPLE_TEAM_ID`, `APPLE_APP_PASSWORD` | secret | Notarization with `notarytool` (app-specific password) |
| `AZURE_TENANT_ID`, `AZURE_CLIENT_ID`, `AZURE_CLIENT_SECRET`, `AZURE_SIGNING_ENDPOINT`, `AZURE_SIGNING_ACCOUNT`, `AZURE_SIGNING_PROFILE` | secret | Windows signing with Azure Trusted Signing (recommended) |
| `WINDOWS_SIGN_PFX_BASE64`, `WINDOWS_SIGN_PASSWORD` | secret | Alternative: an OV/EV code-signing certificate as a `.pfx` |
| `SITE_DEPLOY_KEY` | secret | SSH deploy key with write access to `nearbycoder/sayzap-site` |
| `SITE_ORIGIN`, `SITE_BASE` | variable (optional) | Custom domain / base path overrides for the website |

**Update signing key.** Existing builds trust only the update public key compiled into them. Keep
the matching signing seed safe in `SAYZAP_UPDATE_SIGNING_KEY` (and your password manager). Generate
a fresh keypair with `cargo run -q -p sayzap-keygen -- keypair` only if you intend to ship a
transition release first.

## Code signing

**macOS.** With the Apple secrets present, `package.sh` signs the app and engine with the hardened
runtime (`packaging/macos/entitlements.plist`: microphone), signs the `.dmg`, submits it to Apple's
notary service, and staples the ticket. Without them, the build is ad-hoc signed and Gatekeeper
requires **System Settings → Privacy & Security → Open Anyway** on first launch.

**Windows.** CI stages the app (`package.ps1 -StageOnly`), signs every `.exe` and `.dll`, bundles
the zip and NSIS installer (`-BundleOnly`), and signs the installer. Without signing secrets,
SmartScreen requires **More info → Run anyway** on first launch.

**Linux.** Packages aren't signed; `SHA256SUMS.txt` lets users verify downloads.

## CI on public GitHub-hosted runners

- **Every push and pull request** runs the full matrix across Linux, Windows, and macOS: unit &
  headless UI tests, engine tests, packaging, real speech transcription smoke tests, headless UI
  screenshot artifacts (`screens-linux`, `screens-windows`, `screens-macos`), X11 / Win32 text
  insertion tests, and Windows silent install/uninstall checks.
- **Public-repo safety:** the workflow uses `pull_request` (never `pull_request_target`), and all
  signing/release secrets are only accessed on trusted `push` / tag / `workflow_dispatch` events.
- **Caches:** Cargo (`Swatinem/rust-cache`) and the LunarG Vulkan SDK.
