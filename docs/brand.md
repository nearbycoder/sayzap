# Sayzap — brand & product brief

## Name and pitch

**Sayzap** — say it, zap, it's typed.

> Free. Open source. No account.
> Hold a key. Say it. Zap — clean, punctuated text lands right where your cursor is.
> Everything runs on your computer, under the MIT license.

Taglines (pick per context):
- "Say it. Zap. It's typed."
- "Free. Open source. No account."
- "Dictation that zaps. Privacy that stays."
- "Your voice never leaves your machine."

Voice: energetic, playful, direct, a little cheeky — never snarky about competitors. Short
sentences. Verbs first. Concrete numbers over adjectives.

## Visual identity

Energetic and playful: bright, sound-reactive visuals; bold sans-serif with monospace accents.

| Token | Hex | Use |
| --- | --- | --- |
| Ink | `#0F0E14` | dark background, text on light |
| Paper | `#FBF8F3` | light background |
| Volt (primary) | `#7C5CFF` | primary accent, links, focus |
| Pop | `#FF4D8D` | secondary accent, waveform end |
| Zap | `#FFD23F` | the bolt, highlights, CTA |
| Mint | `#2EE6A6` | success, "on-device" & MIT badges |
| Tangerine | `#FF8A3D` | warnings, occasional accent |

Waveform gradient: Volt → Pop → Zap (left to right). The logo mark is a rounded square with a
Volt→Pop gradient holding waveform bars whose middle bar is a yellow lightning bolt
(`assets/brand/sayzap-icon.svg`). The wordmark is lowercase **sayzap** in Bricolage Grotesque.

Type:
- Display/headings: **Bricolage Grotesque** (SIL OFL 1.1), ExtraBold/Bold, tight tracking.
- Body: Inter (OFL) / Bricolage Grotesque Regular.
- Mono accents: **JetBrains Mono** (OFL) for hotkeys, model names, numbers, code, labels.
- Self-host every font (no Google Fonts CDN — no third-party requests).

Motion: springy, quick (200–350 ms), honours `prefers-reduced-motion`.

## Product facts (source of truth for copy)

- Platforms: **Windows 10/11 (x64), macOS 13+ (Apple silicon and Intel), Linux x64** (X11 and
  Wayland; AppImage and `.deb`).
- License: **Free and open source (MIT)**. No account, no subscription, no telemetry.
- How it works: hold the push-to-talk hotkey (or tap the toggle hotkey), speak, release. Sayzap
  transcribes on-device, cleans up the text, and types it into the focused app. If an app won't
  accept typed input, Sayzap pastes it and then restores whatever was on your clipboard.
- Default hotkeys: push-to-talk **Right Option** (macOS) / **Right Ctrl** (Windows & Linux),
  double-tap for hands-free; toggle **Ctrl+Alt+Space** (`⌃⌥Space` on Mac). All configurable.
- Floating mini-HUD with a live waveform; never steals focus.
- Speech-to-text: OpenAI Whisper models (MIT) running locally via `whisper.cpp`; GPU acceleration
  with Metal (Mac) or Vulkan (Windows/Linux), CPU fallback; 99 languages with automatic language
  detection; streaming partial results while you talk.
- AI cleanup on-device with a small local language model (Qwen3.5, Apache-2.0): punctuation and
  capitalization, filler-word removal ("um", "uh", "you know"), self-corrections, plus optional
  rewrite modes — **Email, Chat message, Notes (bullets), Code comment**.
- Custom vocabulary (names, jargon) and text replacements; per-app style rules (e.g. Slack →
  Chat, Mail → Email, VS Code → Code comment).
- Searchable history of dictations (stored locally; can be turned off or auto-cleared).
- First-run guide for microphone (and on macOS, Accessibility) permissions.
- Lives in the menu bar / system tray. Native app (Rust + Rune, GPU-rendered UI). No Electron.

## Factual subscription comparison (checked Nov 30, 2026)

| | Cost | 1 year | 3 years |
| --- | --- | --- | --- |
| Sayzap | Free & open source (MIT) | $0 | $0 |
| Wispr Flow Pro | $15/mo monthly, or $144/yr billed annually (wisprflow.ai/pricing) | $144–$180 | $432–$540 |
| Superwhisper Pro | $8.49/mo, $84.99/yr, or $249.99 one-time (superwhisper.com) | $84.99–$101.88 | $249.99–$305.64 |

State the check date and link the sources. Compare cost and model only; don't claim unverified
things about competitors.

## Links

- Source & releases (public): https://github.com/nearbycoder/sayzap
- Website (public): https://nearbycoder.github.io/sayzap-site/
- Issues: https://github.com/nearbycoder/sayzap/issues
