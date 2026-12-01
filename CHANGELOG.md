# Changelog

All notable changes to Sayzap are documented here.

## [1.0.0] - 2026-12-01

### Free and open source
- Released Sayzap as completely **free and open-source software under the MIT License**.
- Removed all commercial gates, clocks, and account/payment hooks; existing beta installs quietly
  clean up legacy beta files on first launch and open straight into the full app.
- Moved GitHub Releases and full cross-platform CI (macOS, Windows, Linux) to the public
  `nearbycoder/sayzap` repository.

### UI & polish
- Redesigned the desktop app and floating HUD in light and dark themes, verified headlessly across
  window sizes (`780×560`, `960×700`, `1440×900`) and DPI scales (`1×`, `2×`) on macOS, Windows,
  and Linux.
- Added an About section right in Settings alongside the dedicated About page with version info,
  MIT license details, GitHub source link, and signed update checks.

### Core features
- Global push-to-talk (`Right Option` on macOS, `Right Ctrl` on Windows/Linux), double-tap
  hands-free lock, and `Ctrl+Alt+Space` toggle shortcut.
- On-device speech-to-text with OpenAI Whisper (`whisper.cpp`), streaming live partials across 99
  languages with automatic detection, using Metal (macOS), Vulkan (Windows/Linux), or CPU fallback.
- On-device cleanup and optional Qwen3.5 rewrite modes (Clean, Email, Chat message, Notes,
  Code comment) plus custom vocabulary, replacements, and per-app style rules.
- System-wide text insertion with transient clipboard paste + restore fallback.
- Searchable local history and guided first-run permissions setup.

## [1.0.0-beta.1] - 2026-12-01

- Initial public beta pre-release across macOS (universal), Windows x64, and Linux x64.
