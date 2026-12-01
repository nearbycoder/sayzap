<img src="assets/brand/sayzap-icon.svg" width="72" height="72" alt="">

# Sayzap

**Say it. Zap. It's typed.** Hold a key, talk, let go — clean, punctuated text lands in whatever
app has focus. Speech recognition and the cleanup model run on your computer: no account, no
cloud, no subscription. Windows, macOS (Apple silicon and Intel) and Linux.

- **Hold-to-talk or hands-free.** Hold a key (Right ⌥ Option on a Mac, Right Ctrl elsewhere), or
  double-tap it to keep listening; a global shortcut (Ctrl+Alt+Space) starts and stops too.
- **A floating HUD** with a live waveform and the words as you say them.
- **On-device speech recognition** with Whisper (whisper.cpp), streamed while you talk; about
  0.2 s from letting go to text on an Apple silicon Mac. GPU via Metal, Vulkan (Windows/Linux)
  or CPU, chosen per machine.
- **Cleanup that keeps your words.** Fillers and stutters go, self-corrections ("Tuesday, no wait,
  Wednesday") apply, punctuation and capitals get fixed. An optional local model (Qwen3.5, sized
  to your RAM) rewrites into Email, Chat, Notes or Code comment style.
- **Your vocabulary**, replacements ("my email" → your address), per-app styles (Slack → Chat,
  Mail → Email…), 99 languages with auto-detect.
- **Reliable insertion**: types into the focused app, or pastes and restores your clipboard.
- **Searchable history**, stored only on your computer.
- **Pay once**: 14-day full trial, then 5 free minutes a day forever, or a one-time license
  ($49 launch price, $69 regular) for every 1.x update on up to 3 computers.

| | |
| --- | --- |
| ![Home](site/public/media/app/home-light.png) | ![History](site/public/media/app/history-dark.png) |

## Repository

| Path | What |
| --- | --- |
| `crates/sayzap` | The desktop app: Rune UI, HUD overlay, tray, controller |
| `crates/sayzap-engine` | Speech/LLM engine sidecar: whisper.cpp + llama.cpp on one ggml |
| `crates/sayzap-whisper-sys` | whisper.cpp v1.9.6, vendored, built against llama.cpp's ggml |
| `crates/sayzap-platform` | Per-OS hotkeys, audio capture, text insertion, permissions, autostart |
| `crates/sayzap-core` | Settings, cleanup rules, prompts, models catalog, licensing, history, updates |
| `crates/sayzap-proto` | App ↔ engine wire protocol |
| `crates/sayzap-license` | Offline Ed25519 license keys |
| `tools/` | `sayzap-keygen` (keys, manifests), `sayzap-eval` (latency/quality harness), `icongen` |
| `service/` | Checkout & license service (TypeScript; Cloudflare Workers or Node) |
| `site/` | Marketing site (Astro), published from the public `sayzap-site` repo |
| `packaging/` | `.dmg`, NSIS installer + portable zip, AppImage + `.deb` |

Docs: [ARCHITECTURE.md](ARCHITECTURE.md) · [PAYMENTS.md](PAYMENTS.md) · [RELEASE.md](RELEASE.md) ·
[PRIVACY.md](PRIVACY.md) · [THIRD_PARTY_NOTICES.md](THIRD_PARTY_NOTICES.md) ·
[docs/license-format.md](docs/license-format.md) · [docs/service-api.md](docs/service-api.md)

## Build and run

Needs Rust 1.99+, CMake and a C/C++ toolchain; for GPU builds on Windows/Linux the Vulkan SDK.
The UI framework is [Rune](https://github.com/anomalyco/rune), pinned by git revision in
`Cargo.toml` with the matching `[patch.crates-io]` entries.

```sh
# macOS (Metal)
cargo build --release -p sayzap-engine --features metal
cargo run --release -p sayzap

# Windows / Linux (Vulkan with CPU fallback; backends load at runtime)
cargo build --release -p sayzap-engine --features vulkan,dynamic-backends
scripts/stage-engine.sh target/release target/engine     # the engine plus its ggml libraries and backends
SAYZAP_ENGINE=target/engine/sayzap-engine cargo run --release -p sayzap
```

`SAYZAP_HOME=/some/dir` keeps settings, history and models in one folder (handy for testing).
The app finds the engine next to its own executable, or at `SAYZAP_ENGINE`.

UI work: `rune dev` hot-patches `crates/sayzap/src/ui/**`. Headless renders of any screen
(tooling builds: `--features tooling`, or any debug build):

```sh
cargo run -p sayzap -- --list-scenes
cargo run -p sayzap -- --snap out.png --scene license-trial --theme dark
cargo run -p sayzap -- --hud-preview --snap hud.png --scene listening
cargo run --release -p sayzap --features tooling -- --demo-reel --video reel.mov --duration 9.4 --size 800x450
```

## Tests

```sh
cargo test --workspace --exclude sayzap-engine --exclude sayzap-whisper-sys   # unit + headless UI
cargo test -p sayzap-engine --features metal                                  # engine
SAYZAP_ENGINE=target/release/sayzap-engine cargo run -p sayzap-eval --release -- \
    --models <dir> --stt ggml-large-v3-turbo-q5_0.bin --llm Qwen3.5-2B-Q4_K_M.gguf clip.wav   # real latency/quality
cd service && npm test && npm run e2e                                         # payments, against stripe-mock
```

CI (`.github/workflows/`) runs quick core tests on every push; full Linux and Windows builds,
packages and smoke tests (real speech through the packaged engine, headless UI renders, typing
into a real X11 / Win32 window, silent install/uninstall) on `main` and tags; macOS on tags and
manual runs.

## Status

Pre-release (1.0.0-beta). Installers are unsigned until the signing certificates are set up (see
[RELEASE.md](RELEASE.md)); payments run in test mode against the mock until a Stripe account and
host are configured (see [PAYMENTS.md](PAYMENTS.md)).

Proprietary. © 2026 Sayzap. Third-party components: [THIRD_PARTY_NOTICES.md](THIRD_PARTY_NOTICES.md).
