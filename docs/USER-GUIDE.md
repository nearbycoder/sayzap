# Sayzap User Guide

Complete manual for **Sayzap** — free, open-source (MIT), on-device voice dictation for macOS, Windows, and Linux.

## Table of contents

- [Screens & interface tour](#screens--interface-tour)
- [Hotkeys & dictation modes](#hotkeys--dictation-modes)
- [Text insertion across operating systems](#text-insertion-across-operating-systems)
- [Models, languages & performance](#models-languages--performance)
- [Cleanup, rewrite styles, vocabulary & per-app rules](#cleanup-rewrite-styles-vocabulary--per-app-rules)
- [Dictation history](#dictation-history)
- [Complete settings reference](#complete-settings-reference)
- [Keyboard shortcuts reference](#keyboard-shortcuts-reference)
- [File formats Sayzap reads and writes](#file-formats-sayzap-reads-and-writes)
- [Data storage, backup, migration & deletion](#data-storage-backup-migration--deletion)
- [Updates & upgrading from beta builds](#updates--upgrading-from-beta-builds)
- [Clean uninstall on each OS](#clean-uninstall-on-each-os)

---

## Screens & interface tour

Sayzap lives quietly in your **macOS menu bar** or **Windows / Linux system tray** and opens its native GPU-rendered desktop window whenever you want to adjust settings, review history, or download models.

### First-run guide

When you launch Sayzap for the first time, a four-step setup walks you through permissions, model downloads, and a live test dictation:

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="images/onboarding-welcome-dark.png">
  <source media="(prefers-color-scheme: light)" srcset="images/onboarding-welcome-light.png">
  <img alt="Sayzap first-run welcome screen showing microphone check and setup steps" src="images/onboarding-welcome-light.png">
</picture>

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="images/onboarding-models-dark.png">
  <source media="(prefers-color-scheme: light)" srcset="images/onboarding-models-light.png">
  <img alt="Sayzap first-run model download screen recommending Whisper and Qwen3.5 models sized to your computer" src="images/onboarding-models-light.png">
</picture>

### Home

Your daily dashboard: shows your active push-to-talk key, engine readiness, local word/time-saved counters, your latest dictation (with one-click copy), and a built-in practice box where you can test dictation immediately.

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="images/home-dark.png">
  <source media="(prefers-color-scheme: light)" srcset="images/home-light.png">
  <img alt="Sayzap Home screen with hold-to-talk prompt, local dictation stats, last dictation card, and practice box" src="images/home-light.png">
</picture>

### Floating mini-HUD

While dictating in any other application, a compact translucent pill floats above your screen without stealing keyboard focus:

| Listening (hold-to-talk) | Hands-free locked | Polishing (cleanup) | Done | Clipboard fallback | Error |
| :---: | :---: | :---: | :---: | :---: | :---: |
| ![Listening HUD](images/hud-listening.png) | ![Locked HUD](images/hud-locked.png) | ![Polishing HUD](images/hud-polishing.png) | ![Done HUD](images/hud-done.png) | ![Clipboard HUD](images/hud-clipboard.png) | ![Error HUD](images/hud-error.png) |

### History

Searchable local archive of every dictation, stored solely in `history.jsonl` on your computer. Filter by words, raw transcript, or target app name, copy any entry, inspect what Whisper originally heard, delete individual items, or clear everything.

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="images/history-dark.png">
  <source media="(prefers-color-scheme: light)" srcset="images/history-light.png">
  <img alt="Sayzap History screen showing searchable past dictations with app badges, style tags, and copy actions" src="images/history-light.png">
</picture>

### Styles

Choose your default rewrite style (`Clean`, `Email`, `Chat message`, `Notes`, `Code comment`, or `Verbatim`) and configure per-app rules that automatically switch styles based on which application currently has focus.

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="images/styles-dark.png">
  <source media="(prefers-color-scheme: light)" srcset="images/styles-light.png">
  <img alt="Sayzap Styles screen with six cleanup style cards and per-app style rules" src="images/styles-light.png">
</picture>

### Vocabulary & replacements

Add custom words, proper names, and technical jargon (passed as Whisper's glossary prompt), and configure literal whole-word text replacements applied after every dictation.

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="images/vocabulary-dark.png">
  <source media="(prefers-color-scheme: light)" srcset="images/vocabulary-light.png">
  <img alt="Sayzap Vocabulary screen with custom spellings and text replacement rules" src="images/vocabulary-light.png">
</picture>

### Models

Manage your local Whisper speech models and optional Qwen3.5 cleanup models. Sayzap displays your detected CPU, RAM, and GPU backend (`Metal`, `Vulkan`, or `CPU`), highlights recommended models, downloads with resumable SHA-256 verification, and lets you remove unused models to reclaim disk space.

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="images/models-dark.png">
  <source media="(prefers-color-scheme: light)" srcset="images/models-light.png">
  <img alt="Sayzap Models screen listing Whisper speech models and Qwen3.5 cleanup models with sizes and hardware recommendation" src="images/models-light.png">
</picture>

### Settings

Configure hotkeys, microphone input, language, live streaming preview, GPU acceleration, spoken commands, insertion behavior, clipboard restoration, HUD placement, chimes, history retention, launch at login, theme, and optional update checks.

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="images/settings-dark.png">
  <source media="(prefers-color-scheme: light)" srcset="images/settings-light.png">
  <img alt="Sayzap Settings screen showing hotkey, audio, cleanup, insertion, HUD, history, and update controls" src="images/settings-light.png">
</picture>

### About

Shows the installed version, MIT open-source links (GitHub repository, website, issue tracker), one-click **Show logs**, the **Check now** signed update checker, and embedded third-party open-source notices.

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="images/about-dark.png">
  <source media="(prefers-color-scheme: light)" srcset="images/about-light.png">
  <img alt="Sayzap About screen showing MIT license info, update checker, and third-party notices" src="images/about-light.png">
</picture>

### Native look across macOS, Windows, and Linux

Sayzap adapts default shortcuts, GPU backend badges, and native window framing to each desktop OS:

| macOS (live window, Metal) | Windows (Vulkan) | Linux (X11 / Wayland, Vulkan) |
| --- | --- | --- |
| <picture><source media="(prefers-color-scheme: dark)" srcset="images/macos-window-dark.png"><source media="(prefers-color-scheme: light)" srcset="images/macos-window-light.png"><img alt="Sayzap native macOS window" src="images/macos-window-light.png"></picture> | <picture><source media="(prefers-color-scheme: dark)" srcset="images/windows-about-dark.png"><source media="(prefers-color-scheme: light)" srcset="images/windows-about-light.png"><img alt="Sayzap rendered on Windows" src="images/windows-about-light.png"></picture> | <picture><source media="(prefers-color-scheme: dark)" srcset="images/linux-home-dark.png"><source media="(prefers-color-scheme: light)" srcset="images/linux-home-light.png"><img alt="Sayzap rendered on Linux" src="images/linux-home-light.png"></picture> |

---

## Hotkeys & dictation modes

### Default hotkeys per OS

| Action | macOS | Windows | Linux (X11) | Linux (Wayland) |
| --- | --- | --- | --- | --- |
| **Push-to-talk (hold)** | `Right ⌥ Option` | `Right Ctrl` | `Right Ctrl` | Bind via desktop GlobalShortcuts portal (chord recommended) |
| **Hands-free lock** | Double-tap `Right ⌥ Option` | Double-tap `Right Ctrl` | Double-tap `Right Ctrl` | Use toggle shortcut |
| **Toggle start / stop** | `⌃⌥Space` (`Ctrl+Option+Space`) | `Ctrl+Alt+Space` | `Ctrl+Alt+Space` | `Ctrl+Alt+Space` (portal prompt on first run) |

### Push-to-talk vs. hands-free lock vs. toggle

- **Push-to-talk (default):** Press and hold the push-to-talk key for at least `180 ms`, speak naturally, and release. If you combine the key with another key (e.g., `Right Ctrl + C`), Sayzap immediately cancels capture so normal OS shortcuts keep working.
- **Double-tap lock:** Tap the push-to-talk key twice within `320 ms` to keep listening hands-free (the HUD switches to **Locked** with a Zap border). Tap the key once more to finish and insert your text. Disable in **Settings → Double-tap for hands-free**.
- **Toggle shortcut:** Press `Ctrl+Alt+Space` (`⌃⌥Space` on macOS) once to start listening and again to stop. Useful for longer dictations or Wayland desktops that only bind modifier+key chords.

### Changing hotkeys

Open **Settings → Hotkeys** (or click **Change keys** on the Home screen), choose from common single-modifier presets (`Right Option`, `Right Command`, `Fn` on macOS; `Right Ctrl`, `Right Alt`, `Caps Lock` on Windows/Linux) or record any custom key chord. Changes save immediately to `settings.json` and re-register live without restarting.

---

## Text insertion across operating systems

In **Auto** insertion mode (default), Sayzap types short single-line dictations directly into the focused app so your clipboard is never touched, and automatically switches to transient clipboard paste + restore for multi-line text, long passages, or apps known to drop synthetic keystrokes.

### macOS

- **Permissions required:**
  - **Accessibility** (`System Settings → Privacy & Security → Accessibility`): allows Sayzap to watch the global push-to-talk key (`CGEventTap`) and inject Unicode keystrokes or `⌘V` into the focused app.
  - **Input Monitoring** (`System Settings → Privacy & Security → Input Monitoring`): prompted on newer macOS releases when listening to low-level HID key events.
  - **Microphone** (`System Settings → Privacy & Security → Microphone`): captures speech.
- **How typing works:** Posts `CGEvent` keyboard events carrying Unicode UTF-16 chunks (`≤ 20` units per event, preserving emoji surrogate pairs) to `kCGHIDEventTap`.
- **How paste & restore works:** Snapshots every item and UTType on `NSPasteboard`, writes the transcript tagged with `org.nspasteboard.TransientType` and `org.nspasteboard.AutoGeneratedType` (so clipboard managers ignore it), sends HID-level `⌘V`, waits `600 ms`, and restores the exact prior pasteboard snapshot if `changeCount` hasn't changed.
- **Safety:** When macOS Secure Input is active (password fields, terminal Secure Keyboard Entry), Sayzap refuses to inject keystrokes and notifies you instead.

### Windows

- **Permissions required:** Microphone access (`Settings → Privacy & security → Microphone`). No administrator privileges are needed.
- **How typing works:** Uses Win32 `SendInput` with `KEYEVENTF_UNICODE` in 64-UTF-16-unit chunks. Foreground app detection uses `GetForegroundWindow` + `GetWindowThreadProcessId` + `QueryFullProcessImageNameW` (no UI Automation overhead required).
- **How paste & restore works:** Snapshots all HGLOBAL clipboard formats (`CF_UNICODETEXT`, HTML, RTF, images via `CF_DIB`/`CF_DIBV5`), writes the transcript with `ExcludeClipboardContentFromMonitorProcessing`, `CanIncludeInClipboardHistory`, and `CanUploadToCloudClipboard` set to `0` so Windows Clipboard History and cloud sync ignore it, sends `Ctrl+V`, waits `600 ms`, and restores the snapshot if `GetClipboardSequenceNumber()` is unchanged.
- **Elevated windows:** Windows UIPI blocks standard processes from injecting keystrokes into Administrator windows. Sayzap detects elevated targets (`TOKEN_ELEVATION`), places the text on the clipboard, and displays `"Copied — press Ctrl+V"`.

### Linux on X11

- **How typing works:** Uses XTest (`libxtst`) to type characters supported by the active X11 keyboard layout (automatically mapping spare keycodes when needed). Focused app rules read `_NET_ACTIVE_WINDOW` and `WM_CLASS`.
- **How paste & restore works:** For multi-line text, passages over 240 characters, or characters unavailable in the X11 keymap, Sayzap snapshots the clipboard text via `arboard`, copies the transcript, sends `Ctrl+V` (or `Ctrl+Shift+V` when the focused window is a terminal emulator), and restores the previous clipboard text after `700 ms` if unchanged.

### Linux on Wayland

Wayland isolates applications from global key sniffing and synthetic typing by design. Sayzap integrates with the standard **`xdg-desktop-portal`** D-Bus interfaces:

- **Global hotkeys (`org.freedesktop.portal.GlobalShortcuts`):** Registers the shortcut through your desktop's portal dialog. Because XDG GlobalShortcuts requires a chord rather than a lone modifier key, use a chord such as `Ctrl+Alt+Space`.
- **Typing & pasting (`org.freedesktop.portal.RemoteDesktop`):** Requests a keyboard-only remote desktop session (`types = 1`, `persist_mode = 2`). Your desktop shows a one-time approval prompt and issues a restore token saved to `~/.config/sayzap/remote-desktop-token` so future launches don't re-prompt. Short single-line text is sent via `NotifyKeyboardKeysym`; multi-line or long text (`> 300` chars) uses clipboard + portal `Ctrl+V` (`Ctrl+Shift+V` in terminals).
- **Desktop support:**
  - **KDE Plasma (5.27+ / 6.x)** and **GNOME (45+ / 48+)**: ship both `GlobalShortcuts` and `RemoteDesktop` portals (note: community-verified on real Wayland hardware; CI tests Linux on X11/Xvfb).
  - **Sway, Hyprland, and other wlroots compositors:** portal availability varies by installed `xdg-desktop-portal-*` backend. If `RemoteDesktop` is absent or declined, Sayzap seamlessly falls back to copying text to the clipboard.
- **Clipboard fallback behavior:** Whenever Sayzap cannot send synthetic keystrokes (missing Wayland portal, declined prompt, missing macOS Accessibility, or elevated Windows app), Sayzap copies the transcript to the clipboard and shows **"Copied — press ⌘V / Ctrl+V"** in the HUD without overwriting or restoring the clipboard until you paste it yourself.

### Apps known to need clipboard paste fallback

Sayzap's **Auto** mode automatically switches to clipboard paste + restore for:

- **Remote desktop & virtualization clients (built-in `PREFER_PASTE` list):**
  - macOS: Microsoft Remote Desktop (`com.microsoft.rdc`), Parallels Desktop (`com.parallels`), VMware Fusion (`com.vmware`), VirtualBox (`org.virtualbox`), Citrix Workspace (`citrix`), UTM (`com.utmapp`), TeamViewer (`com.teamviewer`).
  - Windows: Remote Desktop Connection (`mstsc.exe`), VMware (`vmware`), VirtualBox (`virtualbox`), Citrix (`citrix`), AnyDesk (`anydesk`), TeamViewer (`teamviewer`), Parsec (`parsec`).
- **Linux terminals (automatically use `Ctrl+Shift+V` when pasting):** GNOME Terminal, Konsole, xterm, Alacritty, Kitty, Tilix, Terminator, WezTerm, Foot, Ghostty, urxvt, st, Yakuake, Guake.
- **Any multi-line dictation** (prevents `Enter` from prematurely submitting chat messages in Slack, Discord, Messages, or browser forms).
- **Long dictations** (`> 240` characters on macOS/X11, `> 300` on Wayland, `> 400` on Windows) for instant insertion.
- **Apps that ignore synthetic Unicode key events** (certain Java/Swing apps, Wine/Proton apps, games): set **Settings → Insertion → Method** to **Paste** (with **Restore clipboard** enabled).

---

## Models, languages & performance

### Speech-to-text models (Whisper, MIT License)

All Whisper models support **99 languages** with **automatic language detection** (`Settings → Language → Auto`). If you mostly speak one language or frequently mix short phrases, pinning a specific ISO language code (e.g. English, German, Spanish, Japanese) avoids occasional misdetection on very short utterances.

| Model | Download size | Working RAM | Speed | Accuracy | Best for |
| --- | ---: | ---: | :---: | :---: | --- |
| **Whisper Base** (`ggml-base-q5_1.bin`) | 59.7 MB | ~300 MB | ★★★★★ | ★★☆☆☆ | Older laptops, 4 GB RAM, CPU-only machines |
| **Whisper Small** (`ggml-small-q5_1.bin`) | 190.1 MB | ~600 MB | ★★★★☆ | ★★★☆☆ | Everyday laptops without a dedicated GPU |
| **Whisper Large v3 Turbo** (`ggml-large-v3-turbo-q5_0.bin`) | 574.0 MB | ~1.2 GB | ★★★☆☆ | ★★★★★ | Apple silicon Macs & Vulkan GPUs (recommended default with GPU) |
| **Whisper Large v3 Turbo Q8** (`ggml-large-v3-turbo-q8_0.bin`) | 874.2 MB | ~1.6 GB | ★★★☆☆ | ★★★★★ | Maximum accuracy on 16 GB+ machines with GPU |

### Cleanup language models (Qwen3.5 GGUF, Apache-2.0)

| Model | Download size | Working RAM | Best for |
| --- | ---: | ---: | --- |
| **None (Rules only)** | 0 MB | 0 MB | Instant cleanup on low-RAM or CPU-only machines |
| **Qwen3.5 0.8B** (`Qwen3.5-0.8B-Q4_K_M.gguf`) | 532.5 MB | ~1.0 GB | 8 GB RAM machines — fast light cleanup |
| **Qwen3.5 2B** (`Qwen3.5-2B-Q4_K_M.gguf`) | 1.28 GB | ~2.2 GB | 16 GB RAM machines — great self-corrections & rewrites |
| **Qwen3.5 4B** (`Qwen3.5-4B-Q4_K_M.gguf`) | 2.74 GB | ~3.8 GB | 24 GB+ RAM with GPU — highest rewrite fidelity |

### Measured latency on macOS (Apple silicon)

Measured directly on this Apple silicon Mac running the release `sayzap-engine` with **Metal** GPU acceleration (`Whisper Large v3 Turbo q5_0` + `Qwen3.5 2B Q4_K_M`):

- **Typical short dictation (release key → final transcript):** **~181 ms** final Whisper decode + **~118 ms** Qwen3.5 2B Chat rewrite (~0.30 s total end-to-end).
- **Longer 8.0-second clip benchmark:** **236 ms** Whisper decode (**~34× faster than real time**).
- **Rule-based cleanup pass (without LLM):** **< 1 ms**.

### Choosing a model for a slower or CPU-only machine

Sayzap automatically detects your RAM, CPU thread count, and GPU (`models::recommend`) on first run. If transcription feels sluggish after releasing the hotkey:

1. Switch from **Whisper Large v3 Turbo** to **Whisper Small** (190 MB) or **Whisper Base** (60 MB) in **Models**.
2. Keep **Settings → Accuracy** on **Fast** (greedy decoding instead of beam search).
3. On machines with `≤ 8 GB` RAM or no GPU, switch **AI cleanup** off (or use **Qwen3.5 0.8B**). Sayzap's instant rule-based cleanup still removes `"um"`/`"uh"`, collapses stutters, handles `"Tuesday, no wait, Wednesday"`, and applies your custom replacements in under 1 ms.
4. Optional: turn off **Live preview** in Settings so the CPU doesn't run periodic partial decodes while you speak.

---

## Cleanup, rewrite styles, vocabulary & per-app rules

Sayzap cleans up your dictation in two stages:

1. **Rule-based tidy (instant, always available):** Strips English hesitation fillers (`um`, `uh`, `erm`, comma-wrapped `like` / `you know`), collapses function-word stutters (`I I think`, `the the`), applies same-kind self-corrections (`Tuesday, no wait, Wednesday` → `Wednesday`; `at 3, sorry, 4pm` → `at 4pm`), processes spoken commands (`"new line"` → `\n`, `"new paragraph"` → `\n\n`), applies custom replacements, and fixes punctuation spacing.
2. **Optional local AI rewrite (Qwen3.5):** Reshapes wording according to the active style while strictly guarding against hallucinations or dropped content (falling back to the rule-tidied text if validation fails).

### Rewrite modes with before-and-after examples

| Mode | What you said | What Sayzap types |
| --- | --- | --- |
| **Clean** *(default)* | *"so um the meeting is at four no wait five and uh bring the slides"* | `The meeting is at five, and bring the slides.` |
| **Email** | *"hi priya um thanks for the notes yesterday uh could we move our call to thursday at 3 if that works thanks"* | `Hi Priya,`<br><br>`Thanks for the notes yesterday. Could we move our call to Thursday at 3 if that works?`<br><br>`Thanks,` |
| **Chat message** | *"uh yeah sounds good i'll push the fix in like ten minutes"* | `Yeah, sounds good! I'll push the fix in 10 minutes` *(drops stiff trailing period on single sentences)* |
| **Notes** | *"groceries um oat milk coffee beans dark roast uh limes and like you know tortillas"* | `Groceries:`<br>`- Oat milk`<br>`- Dark roast coffee beans`<br>`- Limes`<br>`- Tortillas` |
| **Code comment** | *"um this retries the request like three times with uh exponential backoff and then it gives up"* | `// Retries the request three times with exponential backoff, then gives up.` |
| **Verbatim** | *"um the meeting is at four no wait five"* | `Um, the meeting is at four, no wait, five.` *(skips AI rewrite; light spacing/capitalization only)* |

### Custom vocabulary & text replacements

- **Custom vocabulary (up to 60 terms):** Open **Vocabulary** and add names, acronyms, or domain terms (`Sayzap`, `Kubernetes`, `Qwen3.5`, `Ngozi`). Sayzap sends them as Whisper's `Glossary: ...` initial prompt so spelling and capitalization steer recognition directly.
- **Text replacements:** Add phrase pairs (`say zap` → `Sayzap`, `my email` → `alex@example.com`). Matching is whole-word (so `say zap` never corrupts `essays zapped`), case-insensitive by default (toggle **Case sensitive** per rule), and runs both before and after AI cleanup.

### Per-app style rules

On **Styles**, Sayzap matches the focused app's bundle ID (macOS), executable name (Windows), or `WM_CLASS` (Linux X11) — and optionally the window title (for web apps like Gmail). Built-in starting rules include:

- **Chat message:** Slack, Discord, Microsoft Teams, Telegram, WhatsApp, Apple Messages
- **Email:** Apple Mail, Outlook, Thunderbird, any browser tab titled `Gmail`
- **Code comment:** VS Code (`code`), Xcode, JetBrains IDEs, Zed

You can enable, disable, edit, reorder, or add your own rules freely.

---

## Dictation history

- **Where it's stored:** Plain UTF-8 JSON Lines file `history.jsonl` in Sayzap's data directory (never uploaded anywhere). Each line records timestamp, final text, raw transcript, target app, style, detected language, audio duration, and whether text was typed/pasted or copied to clipboard.
- **Searching:** Open **History** and type into the search box. Search is case-insensitive and matches all query words across the final text, the raw Whisper transcript, and the target app name.
- **Retention & clearing:** In **Settings → History**, toggle recording on/off or set **Keep for** to `30 days`, `90 days` (default), `1 year`, or `Forever`. On **History**, delete individual entries or click **Clear history** to wipe `history.jsonl`.

---

## Complete settings reference

All settings live in `settings.json` inside the config folder and map directly to `crates/sayzap-core/src/settings.rs`:

| Setting (UI) | JSON key | Default | Description |
| --- | --- | --- | --- |
| Push-to-talk hotkey | `ptt_hotkey` | `"rightoption"` (macOS) / `"rightctrl"` (Win/Linux) | Key or chord held while speaking (`""` disables). |
| Toggle hotkey | `toggle_hotkey` | `"ctrl+alt+space"` | Press once to start listening, again to stop. |
| Double-tap for hands-free | `double_tap_lock` | `true` | Double-tap push-to-talk key within 320 ms to lock recording on. |
| Language | `language` | `"auto"` | `"auto"` for automatic detection across 99 languages, or an ISO 639-1 code (`"en"`, `"de"`, `"ja"`, etc.). |
| Speech model | `stt_model` | *(machine recommended)* | Active Whisper model ID (`whisper-base`, `whisper-small`, `whisper-turbo`, `whisper-turbo-q8`). |
| Accuracy | `accuracy` | `"fast"` | `"fast"` (greedy decode) or `"accurate"` (beam search, slightly slower). |
| Live preview | `live_preview` | `true` | Streams partial transcripts into the floating HUD every 0.45 s while you speak. |
| GPU acceleration | `gpu` | `"auto"` | `"auto"` (use Metal/Vulkan when available) or `"off"` (force CPU). |
| Rule-based cleanup | `tidy` | `true` | Instant filler, stutter, self-correction, and punctuation cleanup. |
| AI cleanup | `ai_cleanup` | `true` | Uses the downloaded Qwen3.5 model for smart cleanup and style rewrites. |
| Cleanup model | `llm_model` | *(machine recommended)* | Active Qwen3.5 model ID (`qwen3.5-0.8b`, `qwen3.5-2b`, `qwen3.5-4b`). |
| Default style | `default_style` | `"clean"` | Style used when no per-app rule matches (`clean`, `email`, `chat`, `notes`, `code_comment`, `verbatim`). |
| Per-app rules | `app_rules` | 14 built-in rules | Ordered list of `{ matcher, style, match_title, enabled }`. |
| Custom vocabulary | `vocabulary` | `[]` | Up to 60 spellings passed as Whisper's glossary prompt. |
| Text replacements | `replacements` | `[]` | List of `{ from, to, case_sensitive }` literal substitutions. |
| Spoken commands | `spoken_commands` | `true` | Turns `"new line"` and `"new paragraph"` into line breaks (English). |
| Insertion method | `insert_method` | `"auto"` | `"auto"` (type short single-line, paste long/multi-line/VMs), `"type"` (never touch clipboard), or `"paste"` (always paste). |
| Restore clipboard | `restore_clipboard` | `true` | Restores previous clipboard contents 600–700 ms after pasting. |
| Trailing space | `trailing_space` | `true` | Appends a single trailing space so back-to-back dictations don't collide. |
| HUD position | `hud_position` | `"bottom"` | Anchors floating HUD at `"bottom"` or `"top"` center of the screen. |
| Sounds | `sounds` | `true` | Subtle start/stop acoustic chimes when dictation begins and ends. |
| Save history | `history_enabled` | `true` | Records dictations to local `history.jsonl`. |
| Keep history for | `history_retention_days` | `90` | Auto-prunes entries older than `30`, `90`, `365` days, or `null` (forever). |
| Launch at login | `launch_at_login` | `true` | Starts Sayzap quietly (`--background`) in the menu bar / tray on login. |
| Check for updates | `check_updates` | `true` | Periodically checks GitHub Releases for signed update manifests. |
| Theme | `theme` | `"system"` | `"system"`, `"light"`, or `"dark"`. |
| Microphone | `mic_device` | `null` | `null` follows OS default input device, or pins a specific microphone name. |
| First-run complete | `onboarding_done` | `false` | Set to `true` after finishing or skipping the first-run guide. |

---

## Keyboard shortcuts reference

| Scope | Shortcut | Action |
| --- | --- | --- |
| **Global** | Hold `Right ⌥ Option` (macOS) / `Right Ctrl` (Win/Linux) | Push-to-talk dictation |
| **Global** | Double-tap push-to-talk key | Hands-free lock (tap once to finish) |
| **Global** | `⌃⌥Space` (macOS) / `Ctrl+Alt+Space` (Win/Linux) | Toggle dictation on / off |
| **App window** | `Tab` / `Shift+Tab` | Move keyboard focus across controls |
| **App window** | `Up` / `Down` arrows (sidebar focused) | Navigate between pages |
| **App window** | `Enter` / `Space` | Press focused button or toggle |
| **App window** | `Esc` | Dismiss modal confirmation dialogs |
| **App window** | `⌘W` (macOS) / `Alt+F4` (Win/Linux) | Close window (Sayzap stays running in menu bar / tray) |

---

## File formats Sayzap reads and writes

| File | Format | Read / Write | Purpose |
| --- | --- | --- | --- |
| `settings.json` | UTF-8 JSON (atomic write) | Read & Write | All user settings, vocabulary, replacements, and app rules (`settings.json.bad` backup kept if corrupted). |
| `history.jsonl` | UTF-8 JSON Lines (append + atomic rewrite) | Read & Write | Local dictation history archive. |
| `sayzap.log`, `sayzap.1.log` | Plain UTF-8 text (rotated at 2 MB) | Write | Diagnostic timings and errors only (never text or audio). |
| `models/*.bin` | `ggml` binary weights | Read & Write | Whisper speech models and Silero VAD v6.2. |
| `models/*.gguf` | GGUF quantized weights | Read & Write | Qwen3.5 local cleanup models. |
| `models/*.part` | Partial download buffer | Read & Write | Resumable download temp file (deleted once verified). |
| `models/*.verified` | Plain text (64-char SHA-256 hex) | Read & Write | Marker confirming the model file passed SHA-256 verification. |
| `remote-desktop-token` *(Linux Wayland)* | Plain text token | Read & Write | Persisted `xdg-desktop-portal` RemoteDesktop restore token. |
| `portable.txt` *(Windows portable)* | Empty / marker text file | Read | Signals Sayzap to store all data in `SayzapData\` beside `sayzap.exe`. |
| `update-manifest.json` + `.sig` | JSON + Base64 Ed25519 signature | Read (network) | Verified release metadata fetched during update checks. |
| `*.wav` *(CLI engine only)* | 16-bit PCM WAV (`sayzap-engine --transcribe`) | Read | Audio input for CLI smoke tests and benchmarks. |

---

## Data storage, backup, migration & deletion

| Folder | macOS | Windows (Installed) | Windows (Portable) | Linux |
| --- | --- | --- | --- | --- |
| **Config** | `~/Library/Application Support/Sayzap` | `%APPDATA%\Sayzap` | `<app dir>\SayzapData\config` | `~/.config/sayzap` |
| **Data** | `~/Library/Application Support/Sayzap` | `%LOCALAPPDATA%\Sayzap` | `<app dir>\SayzapData\data` | `~/.local/share/sayzap` |
| **Logs** | `~/Library/Logs/Sayzap` | `%LOCALAPPDATA%\Sayzap\logs` | `<app dir>\SayzapData\logs` | `~/.local/state/sayzap` |

- **Back up your settings & history:** Quit Sayzap and copy `settings.json` and `history.jsonl` (you don't need to back up the multi-hundred-MB `models/` directory — Sayzap can re-download models on a new machine).
- **Move to another machine:** Copy `settings.json` (and optionally `history.jsonl`) into the new machine's config/data directory before launching Sayzap. Note: update `ptt_hotkey` if moving between macOS (`rightoption`) and Windows/Linux (`rightctrl`).
- **Move storage to a custom folder:** Launch Sayzap with `SAYZAP_HOME=/path/to/folder` (or place `portable.txt` beside `sayzap.exe` on Windows).
- **Delete all data:** Quit Sayzap and remove the folders listed above.

---

## Updates & upgrading from beta builds

- **How updates work:** When **Settings → Check for updates** is enabled (or when you click **Check now** on **About**), Sayzap fetches the latest release metadata from `https://api.github.com/repos/nearbycoder/sayzap/releases?per_page=10`, downloads `update-manifest.json` and `update-manifest.json.sig`, verifies the Ed25519 signature (`SAYZAP-UPDATE-V1`) against the public key built into Sayzap, and presents the release notes and matching installer download (verifying its SHA-256 digest).
- **Upgrading from `v1.0.0-beta.1`:** Install `v1.0.0` directly over your beta install. Your `settings.json`, `history.jsonl`, vocabulary, replacements, app rules, and downloaded models carry over untouched, while obsolete beta files (`license.json`, `usage.json`) are quietly removed on startup.

---

## Clean uninstall on each OS

First quit Sayzap from the menu bar / system tray (and uncheck **Launch at login** in Settings so the autostart entry is removed cleanly).

### macOS

```sh
rm -rf /Applications/Sayzap.app
rm -f  ~/Library/LaunchAgents/io.github.nearbycoder.sayzap.plist
rm -rf ~/Library/Application\ Support/Sayzap ~/Library/Logs/Sayzap
```

*(Optional: remove Sayzap from **System Settings → Privacy & Security → Accessibility / Input Monitoring / Microphone**.)*

### Windows

- **Installed version:** Open **Settings → Apps → Installed apps → Sayzap → Uninstall** (or run `%LOCALAPPDATA%\Programs\Sayzap\Uninstall.exe`). Then optionally delete your data folders:
  ```powershell
  Remove-Item -Recurse -Force "$env:APPDATA\Sayzap", "$env:LOCALAPPDATA\Sayzap" -ErrorAction SilentlyContinue
  ```
- **Portable `.zip`:** Delete the extracted Sayzap folder (including `SayzapData\`).

### Linux

- **Debian / Ubuntu (`.deb`):**
  ```sh
  sudo apt remove sayzap
  ```
- **AppImage:** Delete the `Sayzap-Linux-x86_64.AppImage` file.
- **Remove autostart entry and all user data (both install types):**
  ```sh
  rm -f  ~/.config/autostart/io.github.nearbycoder.sayzap.desktop
  rm -rf ~/.config/sayzap ~/.local/share/sayzap ~/.local/state/sayzap
  ```
