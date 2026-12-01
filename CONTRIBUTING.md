# Contributing to Sayzap

Thank you for helping improve Sayzap! Sayzap is MIT-licensed open-source software, and we welcome bug reports, documentation fixes, platform improvements, UI polish, and new tests.

## Development setup

Follow [docs/BUILDING.md](docs/BUILDING.md) to install the exact Rust toolchain (from `rust-toolchain.toml`), the pinned Rune CLI, CMake, C/C++ build tools, and (on Windows/Linux) the LunarG Vulkan SDK.

Quick sanity check after cloning:

```sh
cargo test --workspace --exclude sayzap-engine --exclude sayzap-whisper-sys
```

## Code style, formatting & lints

Before opening a pull request, run formatting, lints, and tests locally:

```sh
# 1. Format any files you modified
cargo fmt

# 2. Run Clippy across the workspace (excluding vendored C++ bindings if not built)
cargo clippy --workspace --exclude sayzap-engine --exclude sayzap-whisper-sys --all-targets

# 3. Run unit, core, platform, and headless UI tests
cargo test --workspace --exclude sayzap-engine --exclude sayzap-whisper-sys

# 5. If you changed sayzap-engine or sayzap-whisper-sys:
# macOS:
cargo test -p sayzap-engine --features metal
# Windows / Linux (with Vulkan SDK installed):
cargo test -p sayzap-engine --features vulkan,dynamic-backends

# 6. Verify dependency licenses remain compatible across all target triples
python3 scripts/release/rust-licenses.py
```

If you changed documentation or Markdown links, verify them with `lychee`:

```sh
lychee --offline --include-fragments README.md ARCHITECTURE.md CONTRIBUTING.md RELEASE.md SECURITY.md CODE_OF_CONDUCT.md CHANGELOG.md PRIVACY.md THIRD_PARTY_NOTICES.md docs/*.md
```

## Adding or updating UI tests & screenshots

Sayzap's Rune desktop UI supports deterministic headless rendering via `--features tooling` (automatically enabled in debug builds).

1. **Scenes live in [`crates/sayzap/src/scenes.rs`](crates/sayzap/src/scenes.rs).** Each named scene constructs a `Ui` (or `Hud`) state using fictional sample data only — never real names, personal details, or private keys.
2. **Headless UI tests live in [`crates/sayzap/src/tests.rs`](crates/sayzap/src/tests.rs).** When adding a screen, dialog, or control:
   - Add a scene to `SCENES` (or `HUD_SCENES`).
   - Add assertions covering both light and dark themes, multiple window sizes (`780×560`, `960×700`, `1440×900`) and DPI scales (`1×`, `2×`), verifying zero layout overflow, top alignment, accessible names, and keyboard navigation.
3. **Inspect your renders visually:**
   ```sh
   cargo run -p sayzap -- --snap /tmp/check-light.png --scene home --theme light --settle --scale 2 --size 960x700
   cargo run -p sayzap -- --snap /tmp/check-dark.png  --scene home --theme dark  --settle --scale 2 --size 960x700
   ```
4. **Regenerating documentation & website screenshots:**
   When a UI change intentionally alters documented screens, regenerate all shared screenshots, HUD states, the workflow GIF, and the social preview in one command:
   ```sh
   ./scripts/generate-media.sh
   ```
   (Use `./scripts/generate-media.sh --skip-reel` if you only updated app screens and did not change the floating HUD.)

## Privacy & safety guidelines for contributions

- **No telemetry, analytics, or unapproved network calls.** Any new outbound network request must be explicitly user-initiated, documented in [README.md](README.md#privacy-at-a-glance) and [PRIVACY.md](PRIVACY.md), and auditable.
- **No dictated text or audio in logs.** `sayzap.log` records timings and error codes only.
- **No personal data in tests or fixtures.** Use clearly fictional sample names and copy.
- **Keep CI secure for public forks.** Never introduce `pull_request_target` workflows or pass secrets into pull-request jobs.

## Pull request checklist

- [ ] Code is formatted with `cargo fmt --all` and passes `clippy`.
- [ ] All relevant unit, engine, and headless UI tests pass.
- [ ] Docs and screenshots are updated if user-facing behavior or UI changed.
- [ ] Commits are focused and clearly explain *why* the change was made.

By participating in this project, you agree to abide by our [Code of Conduct](CODE_OF_CONDUCT.md).
