<p align="center">
  <img src="assets/brand/sayzap-icon.svg" width="84" height="84" alt="Sayzap logo">
</p>

<h1 align="center">Sayzap</h1>

<p align="center">
  <strong>Say it. Zap. It’s typed.</strong>
</p>

<p align="center">
  Free, open-source (MIT), on-device voice dictation for <strong>macOS, Windows, and Linux</strong>. Hold a key, talk naturally, and let go — clean, punctuated text lands directly where your cursor is in any app. Speech recognition (OpenAI Whisper via <code>whisper.cpp</code>) and optional AI cleanup (Qwen3.5 via <code>llama.cpp</code>) run completely locally on your CPU or GPU, with no account, no cloud, and no telemetry.
</p>

<p align="center">
  <a href="https://github.com/nearbycoder/sayzap/actions/workflows/ci.yml"><img src="https://github.com/nearbycoder/sayzap/actions/workflows/ci.yml/badge.svg" alt="CI status"></a>
  <a href="https://github.com/nearbycoder/sayzap/releases/latest"><img src="https://img.shields.io/github/v/release/nearbycoder/sayzap?color=7C5CFF&label=release" alt="Latest release"></a>
  <a href="LICENSE"><img src="https://img.shields.io/badge/license-MIT-2EE6A6.svg" alt="MIT License"></a>
  <img src="https://img.shields.io/badge/platforms-macOS%20%7C%20Windows%20%7C%20Linux-FF4D8D.svg" alt="Supported platforms: macOS, Windows, and Linux">
</p>

<p align="center">
  <img src="docs/images/sayzap-workflow.gif" width="800" alt="Animated workflow showing Sayzap's floating HUD listening with live waveform and partial captions, polishing text, and typing the cleaned message into a chat app">
</p>

---

## Download

Grab the installer for your system directly from GitHub Releases, or visit the **[Sayzap website](https://nearbycoder.github.io/sayzap-site/download/)** and **[All releases](https://github.com/nearbycoder/sayzap/releases)**:

| Platform | File type | Download | Approx. size | Minimum OS | Checksums |
| --- | --- | --- | ---: | --- | --- |
| **macOS** *(Apple silicon & Intel)* | Universal `.dmg` | [Sayzap-macOS-universal.dmg](https://github.com/nearbycoder/sayzap/releases/latest/download/Sayzap-macOS-universal.dmg) | ~40 MB | macOS 13 (Ventura) | [SHA256SUMS.txt](https://github.com/nearbycoder/sayzap/releases/latest/download/SHA256SUMS.txt) |
| **Windows (x64)** | Per-user installer (`.exe`) | [Sayzap-Windows-x64-Setup.exe](https://github.com/nearbycoder/sayzap/releases/latest/download/Sayzap-Windows-x64-Setup.exe) | ~20 MB | Windows 10 / 11 (64-bit) | [SHA256SUMS.txt](https://github.com/nearbycoder/sayzap/releases/latest/download/SHA256SUMS.txt) |
| **Windows (x64)** | Portable archive (`.zip`) | [Sayzap-Windows-x64-portable.zip](https://github.com/nearbycoder/sayzap/releases/latest/download/Sayzap-Windows-x64-portable.zip) | ~38 MB | Windows 10 / 11 (64-bit) | [SHA256SUMS.txt](https://github.com/nearbycoder/sayzap/releases/latest/download/SHA256SUMS.txt) |
| **Linux (x64)** | AppImage | [Sayzap-Linux-x86_64.AppImage](https://github.com/nearbycoder/sayzap/releases/latest/download/Sayzap-Linux-x86_64.AppImage) | ~41 MB | glibc 2.35+ (Ubuntu 22.04+) | [SHA256SUMS.txt](https://github.com/nearbycoder/sayzap/releases/latest/download/SHA256SUMS.txt) |
| **Linux (x64)** | Debian / Ubuntu package (`.deb`) | [Sayzap-Linux-amd64.deb](https://github.com/nearbycoder/sayzap/releases/latest/download/Sayzap-Linux-amd64.deb) | ~29 MB | Ubuntu 22.04+ / Debian 12+ | [SHA256SUMS.txt](https://github.com/nearbycoder/sayzap/releases/latest/download/SHA256SUMS.txt) |

> **Unsigned builds:** Releases are built on free public GitHub runners and are not yet signed with paid Apple or Microsoft developer certificates. See [First launch on an unsigned build](#first-launch-on-an-unsigned-build) below for the one-time 20-second launch steps.

---

## Features

### Native, calm control center — zero Electron

Sayzap is written in Rust with the GPU-rendered [Rune](https://github.com/anomalyco/rune) UI framework, launching in milliseconds and resting in your menu bar or system tray. Home shows your active push-to-talk key, local stats, latest dictation, and a built-in practice box.

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="docs/images/macos-window-dark.png">
  <source media="(prefers-color-scheme: light)" srcset="docs/images/macos-window-light.png">
  <img alt="Native macOS window of Sayzap Home showing push-to-talk keycap, local dictation counters, latest dictation, and practice box" src="docs/images/macos-window-light.png">
</picture>

### On-device AI cleanup & per-app writing styles

Instant rule-based cleanup strips fillers (`um`, `uh`), collapses stutters, and applies spoken self-corrections (`"Tuesday, no wait, Wednesday"`), while an optional local Qwen3.5 model rewrites into **Clean**, **Email**, **Chat message**, **Notes**, or **Code comment** — switched automatically per focused app (Slack, Mail, VS Code, Gmail, and more).

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="docs/images/styles-dark.png">
  <source media="(prefers-color-scheme: light)" srcset="docs/images/styles-light.png">
  <img alt="Sayzap Styles screen displaying six rewrite modes and per-app rules" src="docs/images/styles-light.png">
</picture>

### Custom vocabulary & literal text replacements

Teach Whisper up to 60 proper names, acronyms, and jargon terms via its glossary prompt, and set up whole-word text replacements (`"say zap"` → `"Sayzap"`, `"my email"` → your address) that run automatically on every dictation.

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="docs/images/vocabulary-dark.png">
  <source media="(prefers-color-scheme: light)" srcset="docs/images/vocabulary-light.png">
  <img alt="Sayzap Vocabulary screen showing custom word list and text replacement rules" src="docs/images/vocabulary-light.png">
</picture>

### Local, searchable history under your control

Every dictation can be saved locally in plain `history.jsonl` so you can search across final text, raw Whisper output, and app names, copy anything in one click, auto-prune after 30 / 90 / 365 days, or turn history off completely.

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="docs/images/history-dark.png">
  <source media="(prefers-color-scheme: light)" srcset="docs/images/history-light.png">
  <img alt="Sayzap History screen showing searchable local dictations with timestamps, app tags, and copy buttons" src="docs/images/history-light.png">
</picture>

### Right-sized local models for 99 languages

Choose Whisper models from **60 MB** (Base) to **874 MB** (Large v3 Turbo Q8) and optional Qwen3.5 cleanup models from **533 MB** to **2.74 GB**, all downloaded from pinned Hugging Face revisions and SHA-256 verified. Sayzap detects your RAM, CPU, and GPU (Metal on macOS, Vulkan on Windows/Linux, automatic CPU fallback) and recommends the best fit.

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="docs/images/models-dark.png">
  <source media="(prefers-color-scheme: light)" srcset="docs/images/models-light.png">
  <img alt="Sayzap Models screen listing Whisper speech models and Qwen3.5 cleanup models with download sizes and recommendations" src="docs/images/models-light.png">
</picture>

### Deep customization — hotkeys, insertion, audio & updates

Pick your push-to-talk key, toggle shortcut, microphone input, language (`Auto` or any of 99 languages), typing vs. clipboard-restoring paste mode, HUD placement, chimes, and optional Ed25519-signed update checks.

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="docs/images/settings-dark.png">
  <source media="(prefers-color-scheme: light)" srcset="docs/images/settings-light.png">
  <img alt="Sayzap Settings screen showing hotkey, language, GPU, insertion, HUD, history, and update options" src="docs/images/settings-light.png">
</picture>

### Native on macOS, Windows, and Linux

One Rust + Rune codebase renders natively with **Metal** on macOS and **Vulkan** (or automatic CPU fallback) on Windows and Linux, adapting default hotkeys (`Right ⌥ Option` on macOS, `Right Ctrl` on Windows and Linux) and insertion APIs to each OS.

<table>
  <tr>
    <th>macOS (native window, Metal)</th>
    <th>Windows (Vulkan / DirectX)</th>
    <th>Linux (X11 &amp; Wayland, Vulkan)</th>
  </tr>
  <tr>
    <td>
      <picture>
        <source media="(prefers-color-scheme: dark)" srcset="docs/images/macos-window-dark.png">
        <source media="(prefers-color-scheme: light)" srcset="docs/images/macos-window-light.png">
        <img alt="Sayzap running in a native macOS window with Metal acceleration and Right Option push-to-talk" src="docs/images/macos-window-light.png">
      </picture>
    </td>
    <td>
      <picture>
        <source media="(prefers-color-scheme: dark)" srcset="docs/images/windows-about-dark.png">
        <source media="(prefers-color-scheme: light)" srcset="docs/images/windows-about-light.png">
        <img alt="Sayzap rendered on Windows showing Vulkan acceleration, Windows session, and MIT open-source status" src="docs/images/windows-about-light.png">
      </picture>
    </td>
    <td>
      <picture>
        <source media="(prefers-color-scheme: dark)" srcset="docs/images/linux-home-dark.png">
        <source media="(prefers-color-scheme: light)" srcset="docs/images/linux-home-light.png">
        <img alt="Sayzap rendered on Linux showing Right Ctrl push-to-talk and Vulkan acceleration" src="docs/images/linux-home-light.png">
      </picture>
    </td>
  </tr>
</table>

---

## How it works

1. **Launch and check permissions.** On first launch, Sayzap checks your microphone (and on macOS, Accessibility / Input Monitoring for global hotkeys and typing).

   <picture>
     <source media="(prefers-color-scheme: dark)" srcset="docs/images/onboarding-welcome-dark.png">
     <source media="(prefers-color-scheme: light)" srcset="docs/images/onboarding-welcome-light.png">
     <img alt="Step 1: Sayzap first-run welcome and microphone check" src="docs/images/onboarding-welcome-light.png">
   </picture>

2. **Download local models sized to your computer.** Sayzap inspects your hardware and downloads your recommended Whisper speech model (plus optional Qwen3.5 cleanup model) with automatic SHA-256 verification.

   <picture>
     <source media="(prefers-color-scheme: dark)" srcset="docs/images/onboarding-models-dark.png">
     <source media="(prefers-color-scheme: light)" srcset="docs/images/onboarding-models-light.png">
     <img alt="Step 2: Sayzap first-run model download step" src="docs/images/onboarding-models-light.png">
   </picture>

3. **Focus any app and hold your hotkey.** Hold `Right ⌥ Option` on macOS or `Right Ctrl` on Windows and Linux (double-tap for hands-free lock, or press `Ctrl+Alt+Space` / `⌃⌥Space` to toggle). The floating HUD appears with a live sound-reactive waveform and streaming partial captions without stealing focus.

   ![Step 3: Sayzap floating HUD listening with sound-reactive waveform](docs/images/hud-listening.png)

4. **Release — Sayzap polishes and zaps text right at your cursor.** Silero VAD trims silence, Whisper runs the final decode (~181 ms on Apple silicon with `large-v3-turbo`), rule-based cleanup + optional Qwen3.5 polish the wording, and Sayzap types (or transiently pastes and restores your clipboard) straight into your focused app.

   ![Step 4a: Sayzap floating HUD polishing transcript](docs/images/hud-polishing.png) &nbsp; ![Step 4b: Sayzap floating HUD confirming typed word count](docs/images/hud-done.png)

   <picture>
     <source media="(prefers-color-scheme: dark)" srcset="docs/images/onboarding-try-dark.png">
     <source media="(prefers-color-scheme: light)" srcset="docs/images/onboarding-try-light.png">
     <img alt="Step 4: Sayzap test dictation screen confirming clean text typed into the editor" src="docs/images/onboarding-try-light.png">
   </picture>

---

## Getting started

### Installing on each OS

- **macOS:** Open `Sayzap-macOS-universal.dmg` and drag **Sayzap.app** into **Applications**.
- **Windows (installer):** Run `Sayzap-Windows-x64-Setup.exe` — installs per-user into `%LOCALAPPDATA%\Programs\Sayzap` with no administrator prompt required.
- **Windows (portable):** Unzip `Sayzap-Windows-x64-portable.zip` anywhere and run `sayzap.exe`. A `portable.txt` marker keeps all settings, history, and models in `SayzapData\` beside the executable.
- **Linux (AppImage):**
  ```sh
  chmod +x Sayzap-Linux-x86_64.AppImage
  ./Sayzap-Linux-x86_64.AppImage
  ```
  *(Requires FUSE 2: `libfuse2` on Ubuntu 22.04 / Debian 12, `libfuse2t64` on Ubuntu 24.04+. Or pass `--appimage-extract-and-run`.)*
- **Linux (Debian / Ubuntu `.deb`):**
  ```sh
  sudo apt install ./Sayzap-Linux-amd64.deb
  ```

### First launch on an unsigned build

Because release builds are not yet signed with paid Apple or Microsoft certificates, your OS displays a one-time warning on first launch:

- **macOS Gatekeeper:**
  1. Open **Sayzap** once from **Applications**; macOS shows *"Sayzap can't be opened because Apple cannot check it for malicious software."* Dismiss the dialog.
  2. **macOS 15 (Sequoia) and later:** Open **System Settings → Privacy & Security**, scroll down to **Security**, and click **Open Anyway** next to Sayzap, then authenticate.
  3. **macOS 13–14 (Ventura / Sonoma):** Right-click (or Control-click) **Sayzap.app** in **Applications** → **Open** → **Open**.
- **Windows Defender SmartScreen:**
  1. Launch `Sayzap-Windows-x64-Setup.exe` (or `sayzap.exe`).
  2. On **Windows protected your PC**, click **More info**.
  3. Click **Run anyway**.

You can always verify the installer's SHA-256 hash against [`SHA256SUMS.txt`](https://github.com/nearbycoder/sayzap/releases/latest/download/SHA256SUMS.txt) or compile from source ([`docs/BUILDING.md`](docs/BUILDING.md)).

### Permissions Sayzap asks for

| OS | Permission | Why Sayzap needs it | How to grant or revoke |
| --- | --- | --- | --- |
| **macOS** | **Microphone** | Captures your voice locally while the hotkey is held. | Prompted in first-run guide; change anytime in **System Settings → Privacy & Security → Microphone**. |
| **macOS** | **Accessibility** | Watches your global push-to-talk key (`CGEventTap`) and types/pastes text into the focused app. | Guided in first-run step 2 (below); manage in **System Settings → Privacy & Security → Accessibility**. |
| **macOS** | **Input Monitoring** | Required on recent macOS versions to listen for low-level HID key events. | Manage in **System Settings → Privacy & Security → Input Monitoring**. |
| **Windows** | **Microphone** | Captures your voice locally while the hotkey is held. | **Settings → Privacy & security → Microphone** → enable desktop app access. |
| **Linux (Wayland)** | **GlobalShortcuts & RemoteDesktop portals** | Registers global shortcuts and sends keystrokes across Wayland's app isolation. | One-time desktop prompt (KDE Plasma / GNOME); revoke via your desktop portal settings or delete `~/.config/sayzap/remote-desktop-token`. |

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="docs/images/onboarding-accessibility-dark.png">
  <source media="(prefers-color-scheme: light)" srcset="docs/images/onboarding-accessibility-light.png">
  <img alt="Sayzap macOS first-run Accessibility permission step explaining why Accessibility is needed and opening System Settings" src="docs/images/onboarding-accessibility-light.png">
</picture>

### First-run guide & finding Sayzap afterwards

The four-step first-run guide checks your microphone, walks through macOS Accessibility (if on macOS), downloads your recommended local models, and lets you try one test dictation before entering **Home**.

Once running, closing the main window keeps Sayzap active in the background:
- **macOS:** Click the Sayzap bolt icon in the **menu bar** (top-right) → **Open Sayzap** (or launch from **Applications** / Spotlight).
- **Windows:** Click the Sayzap icon in the **system tray** (notification area near the clock), or open **Sayzap** from the **Start menu**.
- **Linux:** Click the **system tray** icon (requires the AppIndicator extension on stock GNOME), or open **Sayzap** from your desktop **app launcher** (`sayzap`).

---

## System requirements

| Requirement | macOS | Windows | Linux |
| --- | --- | --- | --- |
| **OS version** | macOS 13 (Ventura) or later | Windows 10 or Windows 11 (64-bit) | glibc 2.35+ (Ubuntu 22.04+, Debian 12+, Fedora 40+, Arch) |
| **CPU & architecture** | Apple silicon (`arm64`) or Intel (`x86_64` with AVX2) | 64-bit `x86_64` | 64-bit `x86_64` |
| **RAM** | 8 GB minimum (16 GB+ recommended for Turbo + Qwen3.5 2B; 4 GB works with Whisper Base + rules-only cleanup) | Same | Same |
| **GPU & CPU fallback** | **Metal** (Apple silicon & Intel); automatic CPU fallback | **Vulkan** (NVIDIA, AMD, Intel); automatic CPU fallback when no Vulkan GPU/driver is present | **Vulkan** via Mesa/vendor ICD; automatic CPU fallback when no Vulkan GPU/driver is present |
| **Disk space** | ~100 MB installed app + **60 MB–874 MB** speech model + optional **533 MB–2.74 GB** Qwen3.5 model | Same | Same |
| **Audio & display (Linux)** | CoreAudio | WASAPI | **PipeWire** (via `pipewire-alsa` / `pipewire-pulse`), PulseAudio, or ALSA. **X11** tested in CI (Ubuntu 22.04 + Xvfb + xterm); **Wayland** portal support (`GlobalShortcuts` + `RemoteDesktop`) implemented for recent KDE Plasma and GNOME with clipboard fallback elsewhere (Wayland hardware is community-tested). |

---

## Privacy at a glance

- **Stays 100% on your device:** microphone audio (in memory only, never saved), Whisper transcripts, Qwen3.5 rewrites, custom vocabulary, per-app rules, settings (`settings.json`), optional local history (`history.jsonl`), and diagnostic logs (`sayzap.log`, which record timings and errors only — never dictated text or audio).
- **Zero accounts, zero telemetry, zero analytics, zero crash uploads.**
- **Every outbound network request Sayzap can ever make (2 total):**
  1. **Model downloads (on demand):** `https://huggingface.co/ggerganov/whisper.cpp/resolve/<pinned-rev>/...` and `https://huggingface.co/unsloth/Qwen3.5-*-GGUF/resolve/<pinned-rev>/...` — only when you download a model; every file is SHA-256 verified against the hardcoded catalog in [`crates/sayzap-core/src/models.rs`](crates/sayzap-core/src/models.rs).
  2. **Update check (optional — disable in Settings):** `https://api.github.com/repos/nearbycoder/sayzap/releases?per_page=10` (plus downloading `update-manifest.json` and `update-manifest.json.sig` from GitHub Releases) — verified with an embedded Ed25519 public key before offering any update.

Read the full policy in [PRIVACY.md](PRIVACY.md).

---

## Build from source

Requires Rust `1.99.1` (auto-installed from `rust-toolchain.toml`), CMake, a C/C++ toolchain, and (on Windows/Linux for GPU acceleration) the LunarG Vulkan SDK:

```sh
git clone https://github.com/nearbycoder/sayzap.git
cd sayzap

# macOS (Metal)
cargo build --release -p sayzap-engine --features metal
cargo run --release -p sayzap

# Linux / Windows (Vulkan with automatic CPU fallback)
cargo build --release -p sayzap-engine --features vulkan,dynamic-backends
scripts/stage-engine.sh target/release target/engine
SAYZAP_ENGINE=target/engine/sayzap-engine cargo run --release -p sayzap
```

For full per-OS prerequisites (`apt`, `dnf`, `pacman`, Visual Studio Build Tools, Xcode CLT), `rune dev`, testing, packaging, and troubleshooting, see **[docs/BUILDING.md](docs/BUILDING.md)**.

---

## Documentation index

| Document | What it covers |
| --- | --- |
| [docs/USER-GUIDE.md](docs/USER-GUIDE.md) | Complete manual: every screen, hotkeys, text insertion per OS (including Wayland portals & clipboard fallback), models & measured latency, cleanup modes, settings reference, shortcuts, file formats, backups, and uninstall |
| [docs/BUILDING.md](docs/BUILDING.md) | Full build, run, test, screenshot regeneration, and packaging guide for macOS, Windows, and Linux |
| [docs/TROUBLESHOOTING.md](docs/TROUBLESHOOTING.md) | FAQ, unsigned-app warnings, permissions fixes, audio/display issues, Linux Wayland quirks, GPU fallback, and log collection |
| [ARCHITECTURE.md](ARCHITECTURE.md) | System diagram, crate map, threading model, sidecar IPC, storage/security boundaries, model management, and signed updates |
| [PRIVACY.md](PRIVACY.md) | Privacy commitments and exact outbound network endpoints |
| [RELEASE.md](RELEASE.md) | How maintainers cut cross-platform releases from version tags on GitHub Actions |
| [CONTRIBUTING.md](CONTRIBUTING.md) | Development workflow, `cargo fmt` / `clippy`, UI testing, and PR checklist |
| [SECURITY.md](SECURITY.md) | Supported versions and private vulnerability reporting |
| [CODE_OF_CONDUCT.md](CODE_OF_CONDUCT.md) | Community standards (Contributor Covenant v2.1) |
| [CHANGELOG.md](CHANGELOG.md) | Release history |
| [THIRD_PARTY_NOTICES.md](THIRD_PARTY_NOTICES.md) | Complete third-party software, model, and font licenses |

---

## Contributing, license & acknowledgements

Contributions, bug reports, hardware reports (especially on Linux Wayland and Windows Vulkan GPUs), and pull requests are welcome — see [CONTRIBUTING.md](CONTRIBUTING.md) and our [issue tracker](https://github.com/nearbycoder/sayzap/issues).

Sayzap is licensed under the **[MIT License](LICENSE)** — © 2026 nearbycoder and contributors.

Built on the shoulders of open-source projects:
- **[Rune](https://github.com/anomalyco/rune)** — native GPU-rendered Rust UI framework
- **[OpenAI Whisper](https://github.com/openai/whisper)** & **[whisper.cpp](https://github.com/ggml-org/whisper.cpp)** (MIT) — on-device speech recognition
- **[llama.cpp](https://github.com/ggml-org/llama.cpp)** (MIT) & **[Qwen3.5](https://huggingface.co/Qwen)** (Apache-2.0, GGUF quantizations by Unsloth) — local text cleanup and rewrites
- **[Silero VAD](https://github.com/snakers4/silero-vad)** (MIT) — fast voice-activity detection
- **[Bricolage Grotesque](https://github.com/ateliertriay/bricolage)**, **[Inter](https://rsms.me/inter/)**, and **[JetBrains Mono](https://www.jetbrains.com/lp/mono/)** (SIL OFL 1.1) — typography
