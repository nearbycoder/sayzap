# Privacy: what Sayzap does with your data

This is the engineering account of Sayzap's data handling, kept in sync with the code. The
user-facing privacy policy on the website (`site/src/pages/privacy.astro`) is a **draft for legal
review**.

## In one paragraph

Your voice and your words never leave your computer. Speech recognition and text cleanup run
locally. There is no account, no telemetry, no analytics, no crash reporting and no advertising
SDK. The app goes online only to download the models you choose (Hugging Face) and, unless you turn
it off, to check GitHub Releases for updates. Buying happens on the website, not in the app.

## Microphone

- The microphone opens when you press the hold-to-talk key (or the start shortcut / Start
  button) and closes when the dictation ends. A tap that turns out not to be a hold discards the
  captured audio. There is no always-on listening and no wake word.
- Audio stays in memory, is streamed to the local engine process over a pipe, and is discarded
  after transcription. It is never written to disk and never sent anywhere.

## What's stored on your computer

| What | Where | Notes |
| --- | --- | --- |
| Settings, vocabulary, replacements, per-app styles | `settings.json` in the config folder | |
| License | `license.json` in the config folder | The key, as entered |
| Trial start and today's free-plan usage | `usage.json` in the config folder | Seconds dictated per day |
| History | `history.jsonl` in the data folder | Final text, raw transcript, app name, style, language, time. Can be turned off, auto-deleted after 30/90/365 days, or cleared |
| Models | `models/` in the data folder | Downloaded model files |
| Logs | logs folder | Diagnostics: timings, model names, which app text was sent to, errors. Never audio or dictated text |

Folders: macOS `~/Library/Application Support/Sayzap`, `~/Library/Logs/Sayzap`; Windows
`%APPDATA%\Sayzap`, `%LOCALAPPDATA%\Sayzap`; Linux `~/.config/sayzap`, `~/.local/share/sayzap`,
`~/.local/state/sayzap`. The portable Windows build keeps everything in `SayzapData` next to the
executable. Uninstalling leaves these folders so a reinstall keeps your settings; delete them to
remove everything.

## Network requests (all of them)

| When | To | Sends |
| --- | --- | --- |
| You download a model | `huggingface.co` (pinned commit URLs) | A plain HTTPS GET; standard headers. Files are checked against SHA-256 values built into the app |
| Update check (default on, can be turned off) | `api.github.com`, `github.com` | A GET for the release list and the signed update manifest, with a `Sayzap/<version>` user agent |
| You click Buy, Lost your key, or a link | Your browser opens the website | Nothing from the app beyond the URL |

The app never contacts the payment service. Activation is offline: the key is verified with a
public key compiled into the app.

## Permissions

- **Microphone** (all platforms): to hear you while you dictate.
- **Accessibility** (macOS): to notice the hold-to-talk key system-wide and to type into other
  apps. Sayzap reads the frontmost app's name and window title only to pick the per-app style; it
  does not read screen contents or other apps' text.
- **Input Monitoring** (macOS, if asked): some macOS versions list the key listener here too.
- **Wayland portals** (Linux): GlobalShortcuts for the hotkey, RemoteDesktop to type; the desktop
  asks you to approve both.

## Clipboard

When pasting is used (long or multi-line text, or the Paste setting), Sayzap puts the text on the
clipboard, presses paste, and then restores what you had before — unless you copied something new
in the meantime. The temporary contents are marked as transient/excluded so clipboard managers and
Windows clipboard history skip them.

## Purchases

Checkout runs on the website with Stripe (card data goes to Stripe, never to Sayzap). The license
service stores the purchase email, the Stripe PaymentIntent id and the issued key, to email the key
and to let you recover it. See the draft privacy policy for retention and processors.
