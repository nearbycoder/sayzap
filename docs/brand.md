# Sayzap — brand & product brief

## Name and pitch

**Sayzap** — say it, zap, it's typed.

> Hold a key. Say it. Zap — clean, punctuated text lands right where your cursor is.
> On-device, private, and yours to keep: pay once, no subscription.

Name check (Nov 30, 2026): no dictation, voice or software product uses "Sayzap"; no GitHub
repositories; `getsayzap.com`, `usesayzap.com`, `sayzapapp.com`, `sayzap.io` unregistered.
`sayzap.com` is an unrelated skincare review blog (different class of goods).

Taglines (pick per context):
- "Say it. Zap. It's typed."
- "Dictation that zaps. Privacy that stays."
- "Talk at the speed of thought. Pay once."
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
| Zap | `#FFD23F` | the bolt, highlights, CTA on dark |
| Mint | `#2EE6A6` | success, "on-device" badges |
| Tangerine | `#FF8A3D` | warnings, occasional accent |

Waveform gradient: Volt → Pop → Zap (left to right). The logo mark is a rounded square with a
Volt→Pop gradient holding five waveform bars whose middle bar is a yellow lightning bolt
(`assets/brand/sayzap-icon.svg`). The wordmark is lowercase **sayzap** in the display face with the
bolt replacing nothing (keep it legible).

Type:
- Display/headings: **Bricolage Grotesque** (SIL OFL 1.1), ExtraBold/Bold, tight tracking.
- Body: Bricolage Grotesque Regular, or Inter (OFL) if a calmer body is needed.
- Mono accents: **JetBrains Mono** (OFL) for hotkeys, model names, numbers, code, labels.
- Self-host every font (no Google Fonts CDN — no third-party requests).

Motion: springy, quick (200–350 ms), honours `prefers-reduced-motion`.

## Product facts (source of truth for copy)

- Platforms: **Windows 10/11 (x64), macOS 13+ (Apple silicon and Intel), Linux x64** (X11 and
  Wayland; AppImage and .deb).
- How it works: hold the push-to-talk hotkey (or tap the toggle hotkey), speak, release. Sayzap
  transcribes on-device, cleans up the text, and types it into the focused app. If an app won't
  accept typed input, Sayzap pastes it and then restores whatever was on your clipboard.
- Default hotkeys: push-to-talk **Right Alt/Option (hold)**… configurable; toggle **Ctrl+Alt+Space**
  (⌃⌥Space on Mac). (Exact defaults may change; the app shows them.)
- Floating mini-HUD with a live waveform; never steals focus.
- Speech-to-text: OpenAI Whisper models (MIT) running locally via whisper.cpp; GPU acceleration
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
  Download ≈ 25–40 MB; models download on first run (≈ 60 MB – 1.9 GB depending on the machine)
  with checksum verification.
- Privacy: no account, no telemetry, no analytics. Audio and text never leave the machine.
  The only network requests: model downloads (Hugging Face) on first run / when you choose a
  model, and an optional update check (GitHub Releases) you can switch off.

## Pricing & licensing

- **$49 launch price** (regular **$69**, shown struck through). One-time purchase.
- Unlocks Sayzap forever, including **all 1.x updates**. Personal license for up to **3 of your
  own computers**, any mix of Windows, Mac and Linux.
- Free download → **14-day trial with everything included** → after that, **5 minutes of
  dictation per day free, forever** (resets at local midnight). Buy any time to remove the limit.
- **14-day refund**, no questions asked (draft policy — owner must approve).
- Activation is offline: the license key is verified on your machine; clicking the activation link
  on the success page (`sayzap://activate?key=…`) unlocks the app instantly.

## Factual subscription comparison (checked Nov 30, 2026)

| | Price | 1 year | 3 years |
| --- | --- | --- | --- |
| Sayzap | $49 once (launch), $69 regular | $49 | $49 |
| Wispr Flow Pro | $15/mo monthly, or $144/yr billed annually (wisprflow.ai/pricing) | $144–$180 | $432–$540 |
| Superwhisper Pro | $8.49/mo, $84.99/yr, or $249.99 lifetime (superwhisper.com) | $84.99–$101.88 | $249.99–$305.64 |

State the check date and link the sources. Compare price and model only; don't claim things
about competitors' features, accuracy or privacy that we haven't verified.

## Links

- Source (private): `github.com/nearbycoder/sayzap`
- Site + downloads (public): `github.com/nearbycoder/sayzap-site` → https://nearbycoder.github.io/sayzap-site/
- Releases: https://github.com/nearbycoder/sayzap-site/releases
- Support email: placeholder `support@sayzap.app` (owner to replace; flagged in the report)
