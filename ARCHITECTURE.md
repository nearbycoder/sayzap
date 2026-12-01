# Sayzap Architecture

Sayzap is a two-process, 100% local desktop application written in Rust with the [Rune](https://github.com/anomalyco/rune) UI framework, paired with a static Astro website. Audio capture, speech recognition, text cleanup, style rewriting, and dictation history stay entirely on your device.

## System overview

```mermaid
flowchart LR
    subgraph UI["sayzap (UI Process · Rust + Rune)"]
        Main["Main Thread\nRune Window (8 views)\nFloating HUD Overlay\nSystem Tray / Menu Bar"]
        Ctrl["Controller Thread\nDictation State Machine\nSettings · Models · History\nSigned Update Checker"]
        Keys["Key Watcher Thread\nCGEventTap / WH_KEYBOARD_LL\nXInput2 / Wayland Portal"]
        Mic["Audio Capture Thread\ncpal → 16 kHz mono f32\nLive HUD Waveform Levels"]
        Ins["Insertion Worker\nCGEvent / SendInput / XTest\nWayland Portal / Clipboard Restore"]

        Main -- "Cmd (crossbeam)" --> Ctrl
        Ctrl -- "Snapshot (AppHandle::update)" --> Main
        Keys -- "Hold / Toggle Events" --> Ctrl
        Mic -- "PCM Frames + RMS" --> Ctrl
        Mic -. "Live<Waveform>" .-> Main
        Ctrl -- "Final Text + AppInfo" --> Ins
    end

    subgraph Engine["sayzap-engine (Sidecar Process)"]
        Proto["Framed Stdio IPC\nu32 len | u8 kind | payload"]
        STT["STT Worker\nwhisper.cpp 1.9.6 + Silero VAD\nStreaming Partials & Final Decode"]
        LLM["LLM Worker\nllama.cpp (Qwen3.5 GGUF)\nStyle Rewrites + Loop Guard"]
        GGML["Single Shared ggml Runtime\nMetal (macOS) · Vulkan / CPU (Win/Linux)"]

        Proto --> STT
        Proto --> LLM
        STT --> GGML
        LLM --> GGML
    end

    subgraph Storage["Local User Folders"]
        Cfg["settings.json"]
        Hist["history.jsonl"]
        Mods["models/*.bin & *.gguf\n+ .verified SHA-256 markers"]
        Logs["sayzap.log (≤ 2 MB)\ntimings & errors only"]
    end

    subgraph Net["Optional Outbound Network"]
        HF["huggingface.co\nPinned Model Downloads"]
        GH["api.github.com\nEd25519 Signed Update Check"]
    end

    Ctrl <-->|"JSON Control + f32 PCM"| Proto
    Ctrl <--> Storage
    Ctrl -. "On demand (SHA-256)" .-> HF
    Ctrl -. "Optional (Ed25519)" .-> GH
```

## Why a two-process sidecar?

1. **Crash isolation.** A GPU driver reset, out-of-memory model load, or C++ assertion inside `whisper.cpp` / `llama.cpp` terminates `sayzap-engine`, never the desktop app. The controller restarts the sidecar with backoff (`0.8 s`, then `15 s` after three consecutive failures) and automatically falls back to CPU mode after repeated GPU crashes.
2. **One shared `ggml`.** Both `whisper.cpp` and `llama.cpp` vendor `ggml`; statically linking both into one process causes symbol collisions and doubles GPU allocations. `crates/sayzap-whisper-sys` compiles vendored `whisper.cpp` v1.9.6 against the `ggml` built by `llama-cpp-sys-2` (with headers in `vendor/ggml-include`), so one `ggml` instance and one GPU context serve both Whisper and Qwen3.5.
3. **Instant startup & tiny UI footprint.** `sayzap` holds zero model weights in its address space, opens its tray icon and window in milliseconds, and loads models asynchronously in `sayzap-engine`.

## Workspace crates and module map

| Crate / Directory | Role | Key modules |
| --- | --- | --- |
| `crates/sayzap` | Main desktop binary (Rune UI + controller) | `main.rs` (boot, single-instance, overlay), `controller.rs` (dictation state machine, engine supervision), `state.rs` (`Ui`, `Cmd`, `Snapshot`), `hud.rs` (floating waveform HUD), `tray.rs` (menu bar/tray), `shortcuts.rs`, `logging.rs`, `scenes.rs` (demo states), `reel.rs` (demo video generator), `tests.rs` (headless UI tests), `ui/{mod,brand,home,history,styles,vocab,models,settings,about,onboarding}.rs` |
| `crates/sayzap-core` | Platform-independent domain logic | `settings.rs` (`Settings` JSON schema), `paths.rs` (per-OS dirs + legacy beta cleanup), `hotkey.rs` (`HoldMachine`), `cleanup.rs` (rule-based tidy pass), `prompts.rs` (Qwen3.5 ChatML prompts + `accept()` safety guard), `styles.rs` (6 styles + per-app matchers), `models.rs` (pinned Hugging Face catalog + resumable SHA-256 downloader + `recommend()`), `history.rs` (append-only JSONL + search + pruning), `updates.rs` (Ed25519 manifest verification + GitHub Releases check), `engine.rs` (sidecar process client) |
| `crates/sayzap-proto` | Wire protocol between `sayzap` and `sayzap-engine` | `lib.rs` (`Request`, `Event`, `Accuracy`, framed stdio encode/decode) |
| `crates/sayzap-platform` | OS integration layer | `audio.rs` (`cpal` capture + windowed-sinc 16 kHz resampler), `keys.rs` (hotkey parser), `sound.rs` (start/stop chimes), `sysinfo.rs` (RAM/CPU/OS info), `macos/{keys,insert,focus,perms,autostart,ffi}.rs`, `windows/{keys,insert,focus,autostart}.rs`, `linux/{keys,insert,focus,x11,portal,autostart}.rs` |
| `crates/sayzap-engine` | Local inference sidecar | `main.rs` (stdio framing + CLI `--devices` / `--transcribe`), `stt.rs` (`whisper.cpp` streaming & final decode + Silero VAD + hallucination filter), `llm.rs` (`llama-cpp-2` Qwen3.5 runner + loop guard), `wav.rs` |
| `crates/sayzap-whisper-sys` | C/C++ build & FFI bindings for `whisper.cpp` | `build.rs`, `src/bindings.rs`, `vendor/whisper.cpp`, `vendor/ggml-include` |
| `tools/keygen` | Maintainer Ed25519 keypair & manifest signer | `sayzap-keygen keypair`, `sayzap-keygen sign-manifest` |
| `tools/eval` | Local latency & rewrite quality benchmark harness | Evaluates Whisper + Qwen3.5 takes and measures timings |
| `tools/icongen` | Brand icon rasterizer | Generates app icon sizes from `assets/brand/sayzap-icon.svg` |
| `site/` | Public Astro 7 website | Static HTML/CSS/TS, interactive hero demo, shared real screenshots, GitHub Pages deploy |
| `packaging/` | Native installers | `macos/package.sh` (universal `.dmg`), `windows/package.ps1` (NSIS `.exe` + portable `.zip`), `linux/package.sh` (AppImage + `.deb`) |

## Threading model

Sayzap separates UI rendering, orchestration, real-time audio/keyboard hooks, and blocking I/O so no operation ever blocks frame rendering or drops audio:

1. **Main thread (Rune UI event loop):** Owns the `wgpu` renderer, main window (`960×700`, minimum `780×560`), non-interactive floating HUD overlay (`OverlaySpec`), and menu bar / system tray icon. Never performs disk I/O, network requests, or inference. Receives immutable state updates via `AppHandle::update(...)`, while waveform amplitudes and elapsed seconds update through lock-free `Live<T>` cells with zero view rebuilds.
2. **Controller thread (`controller.rs`):** Owns `Settings`, `History`, `HoldMachine`, `EngineClient`, and the dictation state machine. Runs a 30 ms ticker handling hold-duration thresholds, double-tap lock windows, permission polling, and engine health checks. Receives user actions over an unbounded `crossbeam_channel<Cmd>`.
3. **Key watcher thread (`sayzap-platform`):**
   - **macOS:** Dedicated `CFRunLoop` hosting an active `CGEventTap` for push-to-talk (requires Accessibility / Input Monitoring).
   - **Windows:** Dedicated Win32 message loop running a `WH_KEYBOARD_LL` hook.
   - **Linux X11:** Event loop reading XInput2 raw key press/release events.
   - **Linux Wayland:** D-Bus signal listeners (`Activated`/`Deactivated`) on `org.freedesktop.portal.GlobalShortcuts`.
4. **Audio capture callback + resampler (`audio.rs`):** `cpal` real-time callback captures PCM frames from the active input device, resamples to 16 kHz mono `f32`, updates HUD waveform levels, and forwards framed PCM chunks to `sayzap-engine`. Opens immediately on key-down (pre-roll) so initial syllables aren't clipped.
5. **Insertion & background worker threads:** Text insertion runs off the controller thread so synthetic keystroke pacing and 600–700 ms clipboard-restore timers never stall UI updates. Model downloads and update checks run on dedicated cancellable worker threads.
6. **Sidecar (`sayzap-engine`):** Reads framed stdin requests (`u32 LE len | u8 kind | payload`: kind `0` = JSON, kind `1` = `u64 session_id` + `f32` PCM) and runs Whisper STT and Qwen3.5 LLM work sequentially on its inference workers, streaming `Partial`, `Final`, `RewriteDone`, `BenchDone`, `Ready`, `Loaded`, and `Error` events on stdout.

## Dictation pipeline, end to end

1. **Key down:** `HoldMachine` (`hotkey.rs`) distinguishes a quick modifier press (ignored), a shortcut chord (cancelled), a push-to-talk hold (`≥ 180 ms`), and a double-tap within `320 ms` (hands-free lock until next tap). The toggle shortcut (`Ctrl+Alt+Space` / `⌃⌥Space`) uses Rune's global shortcut registration.
2. **Streaming listen:** `sayzap-engine` re-decodes the trailing `≤ 26 s` window every `0.45 s` with reduced audio context and emits `Partial` events displayed live in the HUD.
3. **Final decode on key up:** `SessionEnd` aborts any in-flight partial, runs Silero VAD v6.2 to strip silence (returning "Didn't catch that" if no speech is present), runs Whisper with the user's custom vocabulary glossary as `initial_prompt`, and strips known Whisper silence hallucinations (e.g. "Thanks for watching").
4. **Rule-based cleanup (`cleanup.rs`):** Instant pass on every dictation — normalizes whitespace, applies spoken line/paragraph commands (`new line`, `new paragraph`), removes English hesitation fillers (`um`, `uh`, comma-wrapped `like`/`you know`) with list- and discourse-aware comma preservation, collapses short function-word stutters, applies same-kind self-corrections (`Tuesday, no wait, Wednesday` → `Wednesday`), applies user replacements, fixes punctuation spacing, and trims a lone trailing period in `Chat` style.
5. **Optional LLM rewrite (`prompts.rs` + `llm.rs`):** Determines active style from per-app rules (`styles.rs`) or default style. Sends the tidied text wrapped inside `<dictation>…</dictation>` tags with greedy decoding and a loop guard. `accept()` validates output length, word overlap, and tag leakage — falling back silently to the rule-tidied text if the model misbehaves. Re-applies user replacements afterwards.
6. **System-wide insertion (`sayzap-platform`):** Types short single-line text directly (`CGEvent` Unicode strings on macOS, `SendInput` `KEYEVENTF_UNICODE` on Windows, XTest on Linux X11, `RemoteDesktop` portal keysyms on Wayland) or pastes long/multi-line text and incompatible apps via transient clipboard + restore.

## Storage, privacy, and security

### File locations (`crates/sayzap-core/src/paths.rs`)

| Data | macOS | Windows | Linux |
| --- | --- | --- | --- |
| Config (`settings.json`) | `~/Library/Application Support/Sayzap/` | `%APPDATA%\Sayzap\` | `~/.config/sayzap/` |
| Data (`models/`, `history.jsonl`) | `~/Library/Application Support/Sayzap/` | `%LOCALAPPDATA%\Sayzap\` | `~/.local/share/sayzap/` |
| Logs (`sayzap.log`, `sayzap.1.log`) | `~/Library/Logs/Sayzap/` | `%LOCALAPPDATA%\Sayzap\logs\` | `~/.local/state/sayzap/` |

- Setting `SAYZAP_HOME=/path` redirects all three directories into `config/`, `data/`, and `logs/` under that root.
- Placing a `portable.txt` file next to the executable (as the Windows portable `.zip` does) stores everything in `SayzapData/` beside the binary.
- On startup, `Paths::cleanup_legacy_beta_files()` quietly deletes obsolete beta files (`license.json`, `usage.json`) if present while preserving `settings.json`, `history.jsonl`, and `models/`.

### Encryption, permissions, and security boundaries

- **At-rest storage:** `settings.json` and `history.jsonl` are stored as standard plain UTF-8 files in the user's OS profile directory, protected by OS user-account permissions and full-disk encryption (FileVault, BitLocker, LUKS). Sayzap does not invent a custom encryption wrapper or hold secrets/tokens; users who do not want transcripts stored on disk can disable History in Settings (`history_enabled: false`) or configure automatic pruning.
- **No text or audio in logs:** `sayzap.log` (rotated at 2 MB) logs timings, device names, and error messages only.
- **Clipboard protection:** Temporary paste operations set `org.nspasteboard.TransientType` + `org.nspasteboard.AutoGeneratedType` on macOS and `ExcludeClipboardContentFromMonitorProcessing` + `CanIncludeInClipboardHistory` + `CanUploadToCloudClipboard` (`0`) on Windows so clipboard managers and cloud sync ignore transient dictations.
- **Input safety:** Sayzap detects macOS Secure Input (`IsSecureEventInputEnabled`) and elevated Windows Administrator processes (`TOKEN_ELEVATION`), refusing synthetic keystrokes and placing text on the clipboard instead.

## Model management

`crates/sayzap-core/src/models.rs` maintains the static catalog of supported models:

- **Speech (Whisper, MIT):** `whisper-base` (59.7 MB), `whisper-small` (190.1 MB), `whisper-turbo` (`large-v3-turbo-q5_0`, 574.0 MB), `whisper-turbo-q8` (`large-v3-turbo-q8_0`, 874.2 MB).
- **Cleanup LLM (Qwen3.5 GGUF, Apache-2.0):** `qwen3.5-0.8b` (532.5 MB), `qwen3.5-2b` (1.28 GB), `qwen3.5-4b` (2.74 GB).
- **Voice Activity Detection (Silero VAD v6.2, MIT):** `silero-vad` (885 KB), bundled directly inside all release packages.

Every download URL points to a pinned Hugging Face commit revision (never `/resolve/main/`). Downloads support HTTP `Range` resumption via `.part` files, verify the complete SHA-256 hash before renaming into place, delete corrupt `.part` files on mismatch, and write a `.verified` marker containing the expected hex digest so multi-GB weights don't need re-hashing on every launch.

`recommend(machine)` chooses initial STT and LLM defaults based on total RAM, CPU thread count, GPU backend, and dedicated/unified VRAM, and a quick first-run benchmark steps down the speech model if decode latency is too slow for real-time use.

## Update mechanism

`crates/sayzap-core/src/updates.rs` implements a cryptographically verified, opt-out update checker:

1. Queries `https://api.github.com/repos/nearbycoder/sayzap/releases?per_page=10` (only when `check_updates` is enabled or the user clicks **Check now**).
2. Finds the highest semver release containing both `update-manifest.json` and `update-manifest.json.sig`.
3. Verifies the base64 Ed25519 signature over `b"SAYZAP-UPDATE-V1" || manifest_bytes` against the compiled-in verifying key (`UPDATE_PUBLIC_KEY` or build-time `SAYZAP_UPDATE_PUBLIC_KEY`). Unsigned or tampered manifests are rejected with `UpdateError::BadSignature`.
4. Compares versions using strict semver ordering (`is_newer`) and presents the release notes and matching platform download asset, verifying the installer's SHA-256 digest when downloaded.

## UI rendering & headless verification

Sayzap's interface is built with [Rune](https://github.com/anomalyco/rune) (`wgpu` GPU rendering + `rune-kit` accessible controls). Every screen (`Home`, `History`, `Styles`, `Vocabulary`, `Models`, `Settings`, `About`, and the 4-step `First Run` guide) is defined in `crates/sayzap/src/ui/` with shared brand tokens (`ui/brand.rs`) for both light and dark themes.

Headless builds (`cargo build --features tooling` or debug builds) run without a display server or microphone to power:
- Automated layout, overflow, alignment, accessibility, and keyboard-navigation tests (`crates/sayzap/src/tests.rs`).
- Cross-platform CI visual verification (`scripts/ci/smoke-ui.sh` on macOS Metal, Windows WARP, and Linux Mesa Lavapipe).
- One-command regeneration of all documentation and website screenshots, HUD states, and workflow animations (`scripts/generate-media.sh`).
