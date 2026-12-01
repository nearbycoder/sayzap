# Sayzap architecture

Two processes on the user's computer, plus a website and a small payment service that the app
never talks to.

```
┌──────────────────────────── sayzap (UI process, Rust + Rune) ─────────────────────────────┐
│  main thread: Rune app ── window (8 pages + first-run guide) ── HUD overlay ── tray/menu  │
│        ▲ Snapshot (AppHandle::update)               │ Cmd (crossbeam)                      │
│        │                                            ▼                                      │
│  controller thread: dictation state machine, settings, models, licensing, history,        │
│        │            updates, permissions; 30 ms ticker                                     │
│        ├── platform: key watcher thread (CGEventTap / WH_KEYBOARD_LL / XInput2 / portal)   │
│        ├── platform: mic capture (cpal) → 16 kHz mono f32, levels → HUD waveform           │
│        ├── platform: insertion thread (type or paste + clipboard restore)                  │
│        └── EngineClient: spawns and supervises the sidecar; framed stdio                   │
└───────────────────────────────────────────┬────────────────────────────────────────────────┘
                                            │ u32 len | u8 kind | payload  (JSON or PCM)
┌───────────────────────────── sayzap-engine (sidecar) ──────────────────────────────────────┐
│  whisper.cpp 1.9.6 (vendored) + llama.cpp (llama-cpp-2) compiled against ONE ggml          │
│  STT worker: streaming partials, final decode, Silero VAD trim, hallucination filter      │
│  LLM worker: style rewrite (Qwen3.5 GGUF, ChatML, greedy, loop guard)                      │
│  GPU: Metal (macOS, static) · Vulkan + CPU variants as runtime-loaded backends (Win/Linux) │
└────────────────────────────────────────────────────────────────────────────────────────────┘
```

## Why a sidecar

- **Crash isolation.** A GPU driver fault, an out-of-memory model load or a C++ assert takes down
  the engine, not the app. The controller restarts it with backoff (0.8 s, then 15 s after three
  quick failures) and falls back to CPU after repeated GPU failures.
- **One ggml.** whisper.cpp and llama.cpp each vendor ggml; linking both into one binary
  duplicates symbols. `sayzap-whisper-sys` compiles whisper.cpp's sources against the ggml that
  `llama-cpp-sys-2` builds (headers vendored in `vendor/ggml-include`), so one ggml (and one GPU
  context) serves both models.
- **Small, fast UI.** The UI process holds no model memory and starts in milliseconds; the engine
  loads models after the window is up.

The protocol (`crates/sayzap-proto`) is frames of `u32 LE length | u8 kind | payload`: kind 0 is
JSON (`Request`/`Event`), kind 1 is audio (`u64 session id` + f32 PCM). Events: `Ready` (devices,
GPU backend), `Loaded`, `Partial`, `Final`, `RewriteDone`, `BenchDone`, `Error`, `Log`.

## A dictation, end to end

1. **Key down.** The key watcher sees the hold-to-talk key and the controller opens the
   microphone immediately (pre-roll), so the first syllable isn't lost. `HoldMachine`
   (`sayzap-core/src/hotkey.rs`) decides: held ≥ 180 ms → push-to-talk; double-tap within
   320 ms → hands-free until the next tap; the key combined with others → cancelled (it was a
   shortcut). The toggle shortcut (Ctrl+Alt+Space by default) is a Rune global shortcut.
2. **Listening.** Audio is resampled to 16 kHz mono (windowed-sinc) and streamed to the engine;
   levels drive the HUD waveform (`Live` values, no view rebuild). The engine re-decodes the last
   ≤ 26 s every 0.45 s for partials (shown in the HUD) with a reduced audio context.
3. **Key up.** `SessionEnd` aborts any partial in flight and runs the final decode: Silero VAD
   trims silence (no speech → "Didn't catch that"), Whisper decodes with the user's vocabulary as
   the prompt, and a filter drops known hallucinations ("Thanks for watching"). ~0.2 s on an M-series
   Mac with large-v3-turbo.
4. **Cleanup** (`sayzap-core/src/cleanup.rs`, instant, English rules only for fillers):
   spoken commands ("new paragraph"), hesitations (with list- and discourse-aware commas),
   comma-wrapped hedges ("like", "you know"), stutters, same-kind self-corrections ("Tuesday, no
   wait, Wednesday"), replacements, punctuation spacing, capitalization.
5. **Rewrite** (optional, `prompts.rs`): the style comes from the per-app rule for the focused app
   or the default. The LLM gets a system prompt, few-shot examples per style and the text inside
   `<dictation>` tags (it's text to edit, never instructions). `accept()` rejects outputs that
   are too long/short, share too few words, or leak tags; the tidied text is used instead.
   Replacements are applied again afterwards.
6. **Insert** (`sayzap-platform`): Auto types short single-line text and pastes long or multi-line
   text. Pasting snapshots the clipboard (all formats), marks our temporary contents as transient
   so clipboard managers skip them, and restores the snapshot afterwards unless the user copied
   something new in between. Failures (secure input, elevated target, missing permission) fall
   back to "Copied — press ⌘V/Ctrl+V".
7. **Record.** History (`history.jsonl`, retention configurable), stats, and the free-plan usage
   counter; the HUD shows "23 words".

## Platform layer

| | macOS | Windows | Linux X11 | Linux Wayland |
| --- | --- | --- | --- | --- |
| Hold-to-talk key | active `CGEventTap` (needs Accessibility) | `WH_KEYBOARD_LL` hook | XInput2 raw key events | GlobalShortcuts portal (Activated/Deactivated) |
| Typing | `CGEvent` Unicode strings, 20 UTF-16 units/event | `SendInput` `KEYEVENTF_UNICODE` | XTest, unmapped characters via a spare keycode remap | RemoteDesktop portal keysyms (restore token kept) |
| Paste | `NSPasteboard` + ⌘V, full snapshot/restore | clipboard formats snapshot + Ctrl+V, history-exclusion formats | `arboard` + XTest Ctrl+V | `arboard` (data-control protocol) + portal Ctrl+V |
| Focused app | `NSWorkspace` + `AXFocusedWindow` title | `GetForegroundWindow` + process name | `_NET_ACTIVE_WINDOW` | not available (default style) |
| Autostart | LaunchAgent | `Run` key | XDG autostart (`$APPIMAGE` aware) | same |

Elevated (admin) target windows on Windows can't receive input from a normal process; Sayzap
detects them and copies instead. macOS Secure Input (password fields) is detected the same way.

## Models

`sayzap-core/src/models.rs` is the catalog: Whisper base/small/large-v3-turbo (q5_0, q8_0) from
`ggerganov/whisper.cpp`, Qwen3.5 0.8B/2B/4B Q4_K_M from `unsloth/*-GGUF`, each pinned to a
Hugging Face commit with its SHA-256 and size. Silero VAD v6.2 (885 KB) ships with the app.
Downloads resume, are verified before use, and leave a `.verified` marker. `recommend()` picks
models from RAM, cores and GPU (e.g. turbo + 2B on a 16 GB Apple silicon Mac; 4B from 24 GB with a
strong GPU; base + 0.8B on small machines). Licenses: see THIRD_PARTY_NOTICES.md.

## Licensing and trial

- Keys are `SZ1-` + Crockford Base32 of `payload ‖ Ed25519 signature` over the domain
  `SAYZAP-LICENSE-V1` ([docs/license-format.md](docs/license-format.md)). Verification is
  offline with the public key compiled into the app (`SAYZAP_LICENSE_PUBLIC_KEY` at build time;
  without it, the dev/test key). Release builds reject keys flagged as test keys.
- Trial: 14 days from first run, everything unlocked. Then 5 free minutes of dictation per day.
- Activation: paste the key, or click `sayzap://activate?key=…` from the receipt (URL scheme
  registered by each installer; single-instance forwarding hands it to the running app).
  Deactivate shows the key to move it to another computer.

## Updates

The app asks GitHub's API for the latest releases of `nearbycoder/sayzap-site`, downloads
`update-manifest.json` and its `.sig`, and verifies the Ed25519 signature (domain
`SAYZAP-UPDATE-V1`, key compiled in via `SAYZAP_UPDATE_PUBLIC_KEY`) before trusting anything in it.
A newer version is offered with a link; installers are verified against the manifest's SHA-256.
A manifest for a new major version is shown as a paid upgrade. The check can be turned off.

## UI

Rune (GPU-rendered, `wgpu`) with `rune-kit` controls. `ui::view` renders from `Ui` (state +
the controller's latest `Snapshot`); handlers mutate `Ui` or send a `Cmd`. Pages: Home, History,
Styles, Vocabulary, Models, Settings, License, About, plus the first-run guide. Brand tokens live
in `ui/brand.rs` (light/dark palettes, Bricolage Grotesque + JetBrains Mono). Accessibility: every
control has a role and a name, the sidebar is a keyboard-navigable list, dialogs are modal, the
HUD is a polite live region.

`scenes.rs` defines named demo states used three ways: headless renders (`--snap --scene`), the
headless UI tests (`tests.rs`: every scene in both themes, flows, keyboard navigation, accessible
names, no overflow at the minimum window size) and the website's screenshots. `reel.rs` renders the
site's HUD demo video from a real dictation's timings.

## Service and site

`service/` is a host-agnostic function (Web `fetch` API, Web Crypto) that creates Stripe
PaymentIntents, verifies webhook signatures, signs license keys and emails them; see
[PAYMENTS.md](PAYMENTS.md). `site/` is a static Astro site (no tracking) with downloads, checkout,
success and key-recovery pages; its built output is pushed to the public `sayzap-site` repo and
served by GitHub Pages.
