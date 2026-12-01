# Building Sayzap from Source

This guide covers building, running, testing, and packaging Sayzap from source on **macOS**, **Windows**, and **Linux**. Every command matches what runs in [GitHub Actions CI](../.github/workflows/ci.yml).

## Table of contents

- [Prerequisites](#prerequisites)
  - [Rust toolchain and Rune CLI (all platforms)](#rust-toolchain-and-rune-cli-all-platforms)
  - [macOS prerequisites](#macos-prerequisites)
  - [Windows prerequisites](#windows-prerequisites)
  - [Linux prerequisites (apt, dnf, pacman)](#linux-prerequisites-apt-dnf-pacman)
- [Getting the code and models](#getting-the-code-and-models)
- [Building](#building)
  - [Debug builds](#debug-builds)
  - [Release builds & GPU options](#release-builds--gpu-options)
  - [macOS universal binary (Apple silicon + Intel)](#macos-universal-binary-apple-silicon--intel)
- [Running from source](#running-from-source)
  - [Standard launch & `rune dev`](#standard-launch--rune-dev)
  - [Environment variables & CLI flags](#environment-variables--cli-flags)
  - [Logs, config, and data folders](#logs-config-and-data-folders)
  - [Resetting to a clean first run](#resetting-to-a-clean-first-run)
- [Testing](#testing)
  - [Unit, integration, and headless UI tests](#unit-integration-and-headless-ui-tests)
  - [Updating screenshot baselines & shared media](#updating-screenshot-baselines--shared-media)
  - [Running the full CI suite locally](#running-the-full-ci-suite-locally)
- [Packaging installers locally](#packaging-installers-locally)
- [Building the website (optional)](#building-the-website-optional)
- [Troubleshooting](#troubleshooting)

---

## Prerequisites

### Rust toolchain and Rune CLI (all platforms)

Sayzap pins its Rust toolchain in [`rust-toolchain.toml`](../rust-toolchain.toml):

- **Rust:** `1.99.1` (`edition = "2024"`, `resolver = "3"`) — `rustup` installs it automatically when you run `cargo` inside the repository.
- **Rune CLI (optional, for hot-reload development & `rune check`):** pinned to commit `869cddffb6636681b4fca9112638825cf7f3cc1b` (matching `Cargo.toml`).

Install Rust via [rustup](https://rustup.rs/), then optionally install the pinned Rune CLI:

```sh
# Install rustup (macOS / Linux; on Windows use winget install Rustlang.Rustup)
curl --proto '=https' --tlsv1.2 -sSf https://sh.rustup.rs | sh

# Verify the pinned toolchain activates inside the cloned repo
rustc --version   # rustc 1.99.1 (...)

# Optional: install the Rune CLI at the exact pinned revision
cargo install --git https://github.com/anomalyco/rune --rev 869cddffb6636681b4fca9112638825cf7f3cc1b rune-cli
```

Common build tools needed across platforms:
- **CMake** `>= 3.24` (builds vendored `whisper.cpp` and `llama.cpp`)
- **Python 3** `>= 3.10` (license audit script `scripts/release/rust-licenses.py` and release helpers)
- **Git** `>= 2.35`
- **Optional (media & website only):** `ffmpeg` (for `scripts/generate-media.sh`) and **Node.js** `>= 22.12.0` (for `site/` and PNG optimization)

---

### macOS prerequisites

- **OS:** macOS 13 (Ventura) or later (Apple silicon or Intel).
- **Xcode Command Line Tools** (provides `clang`, `clang++`, `lipo`, `iconutil`, `codesign`, Metal SDK):

```sh
xcode-select --install
```

- **CMake & Ninja** (via [Homebrew](https://brew.sh/)):

```sh
brew install cmake ninja
```

- **Optional (universal `.dmg` builds):** add the Intel target when building on Apple silicon (or vice versa):

```sh
rustup target add x86_64-apple-darwin
# On an Intel Mac, also add:
rustup target add aarch64-apple-darwin
```

- **Optional (regenerating docs/site media):**

```sh
brew install ffmpeg node
```

---

### Windows prerequisites

- **OS:** Windows 10 or Windows 11 (64-bit / x64).
- **Visual Studio 2022 Build Tools** (or Visual Studio 2022 Community) with the **Desktop development with C++** workload, including these exact components:
  - `MSVC v143 - VS 2022 C++ x64/x86 build tools` (latest)
  - `Windows 11 SDK` (10.0.22621.0 or newer) or `Windows 10 SDK`
  - `C++ CMake tools for Windows`
  - `C++ Clang tools for Windows` (or standalone LLVM for `bindgen`)
- **LLVM / Clang** (needed by `llama-cpp-sys-2` `bindgen`), **CMake**, **Ninja**, **Git for Windows** (provides Git Bash for `scripts/stage-engine.sh`), **Python 3**, and **NSIS** (for packaging `Setup.exe`):

```powershell
# Install core tools with winget
winget install -e --id Microsoft.VisualStudio.2022.BuildTools --override "--quiet --wait --add Microsoft.VisualStudio.Workload.VCTools --includeRecommended"
winget install -e --id Kitware.CMake
winget install -e --id Ninja-build.Ninja
winget install -e --id LLVM.LLVM
winget install -e --id Git.Git
winget install -e --id Python.Python.3.12
winget install -e --id NSIS.NSIS
```

- **LunarG Vulkan SDK** (required for Vulkan GPU acceleration; skip only if building CPU-only with `-NoVulkan`):

```powershell
$ver = (Invoke-RestMethod https://vulkan.lunarg.com/sdk/latest/windows.json).windows
Invoke-WebRequest "https://sdk.lunarg.com/sdk/download/$ver/windows/vulkansdk-windows-X64-$ver.exe" -OutFile "$env:TEMP\vulkansdk.exe"
& "$env:TEMP\vulkansdk.exe" --accept-licenses --default-answer --confirm-command install
# Open a new terminal so VULKAN_SDK and %VULKAN_SDK%\Bin (glslc.exe) are on PATH
```

---

### Linux prerequisites (apt, dnf, pacman)

Sayzap builds cleanly on x86_64 Linux (Ubuntu 22.04+, Debian 12+, Fedora 40+, Arch Linux). Install C/C++, CMake, Clang/LLVM, audio (ALSA), X11/Wayland headers, Vulkan drivers, and packaging/test utilities:

**Debian / Ubuntu (`apt`):**

```sh
sudo apt-get update
sudo apt-get install -y \
  build-essential cmake ninja-build clang libclang-dev pkg-config python3 curl \
  libxkbcommon-dev libxkbcommon-x11-0 libwayland-dev libasound2-dev \
  libx11-dev libxi-dev libxtst-dev libxcursor1 libxrandr2 \
  mesa-vulkan-drivers libvulkan-dev \
  dpkg-dev desktop-file-utils \
  espeak-ng xvfb xterm xdotool
```

**Fedora / RHEL (`dnf`):**

```sh
sudo dnf install -y \
  gcc gcc-c++ cmake ninja-build clang clang-devel pkgconf-pkg-config python3 curl \
  libxkbcommon-devel libxkbcommon-x11-devel wayland-devel alsa-lib-devel \
  libX11-devel libXi-devel libXtst-devel libXcursor libXrandr \
  mesa-vulkan-drivers vulkan-loader-devel glslc \
  desktop-file-utils espeak-ng xorg-x11-server-Xvfb xterm xdotool
```

**Arch Linux (`pacman`):**

```sh
sudo pacman -S --needed \
  base-devel cmake ninja clang pkgconf python curl \
  libxkbcommon libxkbcommon-x11 wayland alsa-lib \
  libx11 libxi libxtst libxcursor libxrandr \
  vulkan-icd-loader vulkan-headers shaderc mesa \
  desktop-file-utils espeak-ng xorg-server-xvfb xterm xdotool
```

**LunarG Vulkan SDK on Ubuntu/Debian (for `glslc` + current Vulkan C++ headers matching CI):**

```sh
VULKAN_VERSION=$(curl -fsSL https://vulkan.lunarg.com/sdk/latest/linux.json | python3 -c 'import sys,json; print(json.load(sys.stdin)["linux"])')
mkdir -p ~/vulkan-sdk
curl -fsSL "https://sdk.lunarg.com/sdk/download/$VULKAN_VERSION/linux/vulkansdk-linux-x86_64-$VULKAN_VERSION.tar.xz" | tar -xJ -C ~/vulkan-sdk
export VULKAN_SDK="$HOME/vulkan-sdk/$VULKAN_VERSION/x86_64"
export PATH="$VULKAN_SDK/bin:$PATH"
export Vulkan_LIBRARY=/usr/lib/x86_64-linux-gnu/libvulkan.so
```

---

## Getting the code and models

Sayzap uses **no git submodules** — `whisper.cpp` v1.9.6 is vendored under `crates/sayzap-whisper-sys/vendor/`, and the 885 KB Silero VAD v6.2 model (`crates/sayzap/resources/ggml-silero-v6.2.0.bin`) is checked directly into the repository.

```sh
git clone https://github.com/nearbycoder/sayzap.git
cd sayzap
```

### Fetching models manually (optional)

On first launch, Sayzap downloads your chosen speech and cleanup models automatically from pinned Hugging Face revisions and verifies their SHA-256 checksums. You can also download any model ahead of time into Sayzap's `models/` folder (or pass `--model` to `sayzap-engine --transcribe`):

| ID | File | Size | SHA-256 | Pinned URL |
| --- | --- | --- | --- | --- |
| `silero-vad` | `ggml-silero-v6.2.0.bin` | 885 KB | `2aa269b785eeb53a82983a20501ddf7c1d9c48e33ab63a41391ac6c9f7fb6987` | Bundled in `crates/sayzap/resources/` |
| `whisper-base` | `ggml-base-q5_1.bin` | 59.7 MB | `422f1ae452ade6f30a004d7e5c6a43195e4433bc370bf23fac9cc591f01a8898` | `https://huggingface.co/ggerganov/whisper.cpp/resolve/5359861c739e955e79d9a303bcbc70fb988958b1/ggml-base-q5_1.bin` |
| `whisper-small` | `ggml-small-q5_1.bin` | 190.1 MB | `ae85e4a935d7a567bd102fe55afc16bb595bdb618e11b2fc7591bc08120411bb` | `https://huggingface.co/ggerganov/whisper.cpp/resolve/5359861c739e955e79d9a303bcbc70fb988958b1/ggml-small-q5_1.bin` |
| `whisper-turbo` | `ggml-large-v3-turbo-q5_0.bin` | 574.0 MB | `394221709cd5ad1f40c46e6031ca61bce88931e6e088c188294c6d5a55ffa7e2` | `https://huggingface.co/ggerganov/whisper.cpp/resolve/5359861c739e955e79d9a303bcbc70fb988958b1/ggml-large-v3-turbo-q5_0.bin` |
| `whisper-turbo-q8` | `ggml-large-v3-turbo-q8_0.bin` | 874.2 MB | `317eb69c11673c9de1e1f0d459b253999804ec71ac4c23c17ecf5fbe24e259a1` | `https://huggingface.co/ggerganov/whisper.cpp/resolve/5359861c739e955e79d9a303bcbc70fb988958b1/ggml-large-v3-turbo-q8_0.bin` |
| `qwen3.5-0.8b` | `Qwen3.5-0.8B-Q4_K_M.gguf` | 532.5 MB | `bd258782e35f7f458f8aced1adc053e6e92e89bc735ba3be89d38a06121dc517` | `https://huggingface.co/unsloth/Qwen3.5-0.8B-GGUF/resolve/6ab461498e2023f6e3c1baea90a8f0fe38ab64d0/Qwen3.5-0.8B-Q4_K_M.gguf` |
| `qwen3.5-2b` | `Qwen3.5-2B-Q4_K_M.gguf` | 1.28 GB | `aaf42c8b7c3cab2bf3d69c355048d4a0ee9973d48f16c731c0520ee914699223` | `https://huggingface.co/unsloth/Qwen3.5-2B-GGUF/resolve/f6d5376be1edb4d416d56da11e5397a961aca8ae/Qwen3.5-2B-Q4_K_M.gguf` |
| `qwen3.5-4b` | `Qwen3.5-4B-Q4_K_M.gguf` | 2.74 GB | `00fe7986ff5f6b463e62455821146049db6f9313603938a70800d1fb69ef11a4` | `https://huggingface.co/unsloth/Qwen3.5-4B-GGUF/resolve/e87f176479d0855a907a41277aca2f8ee7a09523/Qwen3.5-4B-Q4_K_M.gguf` |

Example manual download & checksum check for `whisper-base`:

```sh
curl -fSL -o ggml-base-q5_1.bin https://huggingface.co/ggerganov/whisper.cpp/resolve/5359861c739e955e79d9a303bcbc70fb988958b1/ggml-base-q5_1.bin
echo "422f1ae452ade6f30a004d7e5c6a43195e4433bc370bf23fac9cc591f01a8898  ggml-base-q5_1.bin" | (sha256sum -c - 2>/dev/null || shasum -a 256 -c -)
```

---

## Building

Sayzap consists of two binaries: **`sayzap`** (the Rune desktop UI + controller) and **`sayzap-engine`** (the Whisper + Qwen3.5 inference sidecar).

### Debug builds

Debug builds compile dependencies at `opt-level = 2` (`[profile.dev.package."*"]` in `Cargo.toml`) so UI rendering and C++ inference remain fast while keeping quick incremental Rust rebuilds and enabling headless tooling (`--snap`, `--tree`, `--hud-preview`) automatically:

```sh
# Build the desktop UI (debug)
cargo build -p sayzap

# Build the inference sidecar (debug)
# macOS (Metal):
cargo build -p sayzap-engine --features metal
# Windows / Linux (CPU-only quick build):
cargo build -p sayzap-engine
```

### Release builds & GPU options

| Target / GPU option | Command | What it does |
| --- | --- | --- |
| **macOS — Metal (recommended)** | `cargo build --release -p sayzap-engine --features metal && cargo build --release -p sayzap` | Statically links the Metal `ggml` backend for Apple silicon & Intel Macs with CPU fallback. |
| **Windows / Linux — Vulkan + CPU fallback (recommended)** | `cargo build --release -p sayzap-engine --features vulkan,dynamic-backends && scripts/stage-engine.sh target/release target/engine && cargo build --release -p sayzap` | Builds Vulkan and CPU `ggml` backends as runtime-loaded modules (`stage-engine.sh` copies `sayzap-engine`, shared libs, and backend `.so`/`.dll` files into `target/engine/`). Supports NVIDIA, AMD, and Intel GPUs without vendor lock-in, and falls back smoothly to CPU if no Vulkan driver exists. |
| **Windows / Linux — CPU only (no Vulkan SDK)** | `cargo build --release -p sayzap-engine --features dynamic-backends && scripts/stage-engine.sh target/release target/engine && cargo build --release -p sayzap` | Builds CPU-only dynamic backends (`SSE4.2`/`AVX`/`AVX2` variants) without requiring the Vulkan SDK. |
| **Release UI with headless tooling** | `cargo build --release -p sayzap --features tooling` | Enables `--snap`, `--tree`, `--list-scenes`, `--hud-preview`, and `--demo-reel` in release builds (omitted from shipped installers to keep binary size small). |

> **Note on CUDA:** Sayzap intentionally uses **Vulkan** (`--features vulkan,dynamic-backends`) instead of CUDA on Windows and Linux so a single installer accelerates NVIDIA, AMD, and Intel GPUs without bundling multi-hundred-MB vendor runtime libraries.

### macOS universal binary (Apple silicon + Intel)

To build a fat universal binary targeting `macOS 13.0+` (`arm64` + `x86_64` with `AVX2`/`FMA`/`F16C`/`BMI2` enabled on Intel):

```sh
rustup target add x86_64-apple-darwin aarch64-apple-darwin
packaging/macos/package.sh --arch universal
```

This runs both target builds with `MACOSX_DEPLOYMENT_TARGET=13.0`, combines `sayzap` and `sayzap-engine` with `lipo`, bundles `Sayzap.icns`, Silero VAD, and license notices, ad-hoc signs the bundle (or Developer ID signs if secrets are set), and produces `packaging/out/Sayzap-macOS-universal.dmg`.

---

## Running from source

### Standard launch & `rune dev`

**macOS (Metal):**

```sh
cargo build --release -p sayzap-engine --features metal
cargo run --release -p sayzap
```

**Windows / Linux (staged dynamic engine):**

```sh
cargo build --release -p sayzap-engine --features vulkan,dynamic-backends
scripts/stage-engine.sh target/release target/engine
SAYZAP_ENGINE=target/engine/sayzap-engine cargo run --release -p sayzap
```

*(On Windows PowerShell: `$env:SAYZAP_ENGINE="target\engine\sayzap-engine.exe"; cargo run --release -p sayzap`.)*

**Hot-reload UI iteration with `rune dev`:**

```sh
# Launches Sayzap with Rune's hot-patch dev profile (`[profile.rune-hot]`)
rune dev
```

You can also inspect individual views or HUD states headlessly without touching your microphone or tray:

```sh
cargo run -p sayzap -- --list-scenes
cargo run -p sayzap -- --snap /tmp/home-dark.png --scene home --theme dark --settle --scale 2 --size 960x700
cargo run -p sayzap -- --hud-preview --snap /tmp/hud.png --scene listening --at 2 --scale 2
```

### Environment variables & CLI flags

| Variable / Flag | Purpose |
| --- | --- |
| `SAYZAP_HOME=/path` | Overrides config, data, and log directories (`<root>/config`, `<root>/data`, `<root>/logs`). Ideal for isolated dev/test runs. |
| `SAYZAP_ENGINE=/path/to/sayzap-engine` | Explicit path to the sidecar binary (defaults to `sayzap-engine` next to the `sayzap` executable). |
| `SAYZAP_LOG_STDERR=1` | Echoes all log lines to stderr in release builds (debug builds echo automatically). |
| `SAYZAP_UPDATE_PUBLIC_KEY=<64 hex>` | Compile-time override for the Ed25519 verifying key embedded in `sayzap-core`. |
| `sayzap --background` | Starts Sayzap minimized in the menu bar / system tray (used by launch-at-login; ignored on first run before onboarding completes). |
| `sayzap-engine --devices` | Prints detected CPU and GPU backends (`Metal`, `Vulkan`) and exits. |
| `sayzap-engine --transcribe clip.wav --model path/to/model.bin [--cpu]` | One-shot CLI speech transcription for smoke testing and benchmarking. |

### Logs, config, and data folders

| Purpose | macOS | Windows | Linux |
| --- | --- | --- | --- |
| **Config** (`settings.json`) | `~/Library/Application Support/Sayzap/` | `%APPDATA%\Sayzap\` | `~/.config/sayzap/` |
| **Data** (`models/`, `history.jsonl`) | `~/Library/Application Support/Sayzap/` | `%LOCALAPPDATA%\Sayzap\` | `~/.local/share/sayzap/` |
| **Logs** (`sayzap.log`, `sayzap.1.log`) | `~/Library/Logs/Sayzap/` | `%LOCALAPPDATA%\Sayzap\logs\` | `~/.local/state/sayzap/` |

*(If `portable.txt` sits beside `sayzap.exe`, all three live under `SayzapData/` in that folder.)*

### Resetting to a clean first run

Quit Sayzap, then remove (or move aside) `settings.json` to re-run the first-run guide while keeping downloaded models, or remove the entire data/config directories for a complete wipe:

```sh
# macOS (reset settings only — keeps downloaded models):
rm -f "$HOME/Library/Application Support/Sayzap/settings.json"

# macOS (complete clean slate):
rm -rf "$HOME/Library/Application Support/Sayzap" "$HOME/Library/Logs/Sayzap"

# Linux (complete clean slate):
rm -rf "${XDG_CONFIG_HOME:-$HOME/.config}/sayzap" \
       "${XDG_DATA_HOME:-$HOME/.local/share}/sayzap" \
       "${XDG_STATE_HOME:-$HOME/.local/state}/sayzap"
```

```powershell
# Windows (PowerShell — complete clean slate):
Remove-Item -Recurse -Force "$env:APPDATA\Sayzap", "$env:LOCALAPPDATA\Sayzap" -ErrorAction SilentlyContinue
```

For temporary testing without touching your real install, simply run with a fresh `SAYZAP_HOME`:

```sh
SAYZAP_HOME=$(mktemp -d) cargo run --release -p sayzap
```

---

## Testing

### Unit, integration, and headless UI tests

```sh
# Core, protocol, platform, and headless Rune UI test suite
# (verifies all scenes in light/dark, sizes 780x560 / 960x700 / 1440x900, 1x/2x scales, accessibility, keyboard nav)
cargo test --workspace --exclude sayzap-engine --exclude sayzap-whisper-sys

# Engine tests (macOS Metal):
cargo test -p sayzap-engine --features metal

# Engine tests (Windows / Linux with Vulkan SDK):
cargo test -p sayzap-engine --features vulkan,dynamic-backends

# Opt-in hardware / network / insertion tests (marked #[ignore]):
cargo test -p sayzap-platform --test insert_windows -- --ignored --nocapture   # Windows Win32 Edit control test
cargo test -p sayzap-core --features net published_release -- --ignored         # Verifies live GitHub signed manifest
```

### Updating screenshot baselines & shared media

Sayzap does not commit brittle pixel-diff golden PNGs in tests (headless UI tests assert live layout geometry, zero overflow, top alignment, accessible names, and text trees directly).

All documentation screenshots (`docs/images/`), website screenshots (`site/public/media/app/`), HUD states, the animated workflow GIF (`docs/images/sayzap-workflow.gif`), the HUD video reel (`site/public/media/demo/`), and the `1280×640` social preview (`docs/images/social-preview.png`) are regenerated by **one single shared script**:

```sh
# Requires cargo, ffmpeg, and site/node_modules (cd site && npm install)
./scripts/generate-media.sh

# Fast variant when only app screens changed (skips re-encoding the 9.4 s HUD video/GIF):
./scripts/generate-media.sh --skip-reel
```

### Running the full CI suite locally

Run the exact same commands and shared scripts executed by [`.github/workflows/ci.yml`](../.github/workflows/ci.yml):

```sh
# 1. Lints
cargo clippy --workspace --exclude sayzap-engine --exclude sayzap-whisper-sys --all-targets

# 2. Unit & headless UI tests
cargo test --release --workspace --exclude sayzap-engine --exclude sayzap-whisper-sys

# 3. Engine tests
# macOS:
cargo test --release -p sayzap-engine --features metal
# Linux / Windows:
# cargo test --release -p sayzap-engine --features vulkan,dynamic-backends

# 4. Dependency license audit (all four target triples)
for t in x86_64-unknown-linux-gnu x86_64-pc-windows-msvc aarch64-apple-darwin x86_64-apple-darwin; do
  python3 scripts/release/rust-licenses.py --target "$t" --out /dev/null
done

# 5. Headless UI render smoke test (writes PNGs to packaging/out/screens-local)
cargo build --release -p sayzap --features tooling
scripts/ci/smoke-ui.sh target/release/sayzap packaging/out/screens-local

# 6. Packaged engine real-speech transcription smoke test (downloads 60 MB Whisper Base once)
# macOS (after packaging):
scripts/ci/smoke-engine.sh packaging/out/Sayzap.app/Contents/MacOS
# Linux (after packaging):
# dpkg-deb -x packaging/out/Sayzap-Linux-amd64.deb /tmp/sayzap-deb && scripts/ci/smoke-engine.sh /tmp/sayzap-deb/opt/sayzap
# xvfb-run -a -s "-screen 0 1280x800x24" scripts/ci/smoke-x11-insert.sh

# 7. Markdown link, anchor, and image path check (if lychee is installed)
lychee --no-progress --include-fragments --exclude-path 'crates/sayzap-whisper-sys/vendor' --exclude-path 'site/node_modules' '**/*.md'
```

---

## Packaging installers locally

Every packaging script outputs into `packaging/out/` and is the exact script called by CI:

| OS | Command | Output(s) | Optional code-signing hook |
| --- | --- | --- | --- |
| **macOS (native arch)** | `packaging/macos/package.sh --arch native` | `Sayzap-macOS-native.dmg` | Set `MACOS_SIGN_IDENTITY` (+ `APPLE_ID`, `APPLE_TEAM_ID`, `APPLE_APP_PASSWORD` for notarization). |
| **macOS (universal)** | `packaging/macos/package.sh --arch universal` | `Sayzap-macOS-universal.dmg` | Same as above; without them, ad-hoc signed with `codesign --sign -`. |
| **Windows (x64)** | `pwsh packaging/windows/package.ps1` | `Sayzap-Windows-x64-Setup.exe`, `Sayzap-Windows-x64-portable.zip` | Set `WINDOWS_SIGN_PFX_BASE64` + `WINDOWS_SIGN_PASSWORD`, or split `-StageOnly` / `-BundleOnly` around Azure Trusted Signing (see [RELEASE.md](../RELEASE.md)). Pass `-NoVulkan` to omit Vulkan. |
| **Linux (x64)** | `packaging/linux/package.sh` | `Sayzap-Linux-x86_64.AppImage`, `Sayzap-Linux-amd64.deb` | Linux packages are unsigned; generate `SHA256SUMS.txt` and signed `update-manifest.json` with `scripts/release/make-release.py`. Pass `--no-vulkan` to omit Vulkan. |

See [RELEASE.md](../RELEASE.md) for tag-triggered release automation and signing key details.

---

## Building the website (optional)

```sh
cd site
npm install
npm run build      # Static output into site/dist/
npm run preview    # Local preview at http://localhost:4322/sayzap-site/
```

---

## Troubleshooting

Real build and runtime errors encountered during Sayzap's development and their fixes:

1. **Cargo fails to resolve or patch `accesskit_unix` when bumping Rune**
   - *Symptom:* `failed to select a version for accesskit_unix` or duplicate crate graph mismatch.
   - *Fix:* Cargo does not inherit `[patch.crates-io]` from git dependencies. Every entry in the workspace `Cargo.toml` `[patch.crates-io]` table — including `accesskit_unix` — must match Rune's exact pinned `rev` (`869cddffb6636681b4fca9112638825cf7f3cc1b`). Run `rune check` after updating Rune.

2. **`sayzap --snap` exits with code 2 (`This build has no headless tooling`)**
   - *Symptom:* Running `--snap`, `--tree`, `--list-scenes`, `--hud-preview`, or `--demo-reel` against a release binary fails with exit code 2.
   - *Fix:* Release builds omit Rune's headless tooling by default. Rebuild with `cargo build --release -p sayzap --features tooling` (or use a debug build `cargo run -p sayzap -- ...`).

3. **Linux CMake cannot find Vulkan headers or `glslc`**
   - *Symptom:* `Could NOT find Vulkan (missing: Vulkan_INCLUDE_DIR glslc)` when building `sayzap-engine --features vulkan,dynamic-backends`.
   - *Fix:* Export `VULKAN_SDK`, prepend `$VULKAN_SDK/bin` to `PATH`, and set `Vulkan_LIBRARY=/usr/lib/x86_64-linux-gnu/libvulkan.so` (or build CPU-only with `--features dynamic-backends` / `packaging/linux/package.sh --no-vulkan`).

4. **Windows `sayzap-engine.exe` exits with `3221225781` (`STATUS_DLL_NOT_FOUND`) or `3221225785` (`STATUS_ENTRYPOINT_NOT_FOUND`)**
   - *Symptom:* Staged or packaged `sayzap-engine.exe` fails to start on another Windows machine.
   - *Fix:* An older `msvcp140.dll` bundled next to the executable shadows the system CRT and breaks startup. `packaging/windows/package.ps1` now reads Visual Studio's `Microsoft.VCRedistVersion.default.txt` (avoiding `OneCore` variants) to bundle the exact CRT version matching the compiler toolset. Always stage with `scripts/stage-engine.sh` and `package.ps1`.

5. **macOS `hdiutil create` fails with `No space left on device`**
   - *Symptom:* `hdiutil create -srcfolder` underestimates HFS+ overhead for universal `.app` bundles.
   - *Fix:* `packaging/macos/package.sh` computes `du -sm` + 24 MB and passes `-size "${SIZE_MB}m"` explicitly. If you modify bundled resources and hit this again, increase the padding margin.

6. **Windows MSBuild fails on `vulkan-shaders-gen` with `error MSB8066` / `Not a file: .../cmake_install.cmake`**
   - *Symptom:* On a clean Windows build with `--features vulkan,dynamic-backends`, MSBuild's parallel execution (`--parallel`) occasionally races `ExternalProject_Add`'s `configure` and `install` steps for `vulkan-shaders-gen`.
   - *Fix:* Re-run with `cargo build --release -j 1 -p sayzap-engine --features vulkan,dynamic-backends` (it reuses every object file already compiled and finishes `vulkan-shaders-gen` serially).

7. **Headless UI renders on Linux CI fail without a physical GPU**
   - *Symptom:* `wgpu` cannot find a Vulkan adapter on headless servers.
   - *Fix:* Install `mesa-vulkan-drivers` and run with `VK_ICD_FILENAMES=/usr/share/vulkan/icd.d/lvp_icd.x86_64.json` so Rune renders via Mesa's Lavapipe software Vulkan driver.
