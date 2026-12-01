# Troubleshooting & FAQ

Common issues, platform quirks, and how to collect logs for a bug report.

## Table of contents

- [Frequently asked questions](#frequently-asked-questions)
- [Unsigned-app warnings on first launch](#unsigned-app-warnings-on-first-launch)
- [Permissions that didn't take](#permissions-that-didnt-take)
- [Audio & microphone problems](#audio--microphone-problems)
- [Text insertion & display problems](#text-insertion--display-problems)
- [Linux desktop & Wayland quirks](#linux-desktop--wayland-quirks)
- [GPU detection & CPU fallback](#gpu-detection--cpu-fallback)
- [Logs & bug report checklist](#logs--bug-report-checklist)

---

## Frequently asked questions

**Is Sayzap really 100% free with no account or limits?**  
Yes. Sayzap is released under the MIT License with zero accounts, zero usage counters, and zero cloud requirements.

**Does Sayzap send my voice or text to any server?**  
No. Speech recognition (Whisper) and cleanup (Qwen3.5) run completely on your device. The only outbound network requests Sayzap ever makes are downloading pinned, SHA-256-verified models from `huggingface.co` on demand and an optional Ed25519-signed update check against `api.github.com` (which you can turn off in Settings).

**Can I run Sayzap completely offline?**  
Yes. After downloading at least one Whisper model (or copying one manually into `models/`), toggle **Settings → Check for updates** off and Sayzap makes zero network requests.

**Why did my clipboard briefly change when dictating a paragraph?**  
For multi-line text, long passages, and remote-desktop/VM apps, Sayzap uses clipboard paste (`⌘V` / `Ctrl+V`) so newlines don't send chat messages prematurely, tags the entry as transient so clipboard managers ignore it, and restores your previous clipboard after ~600 ms. You can force pure keystroke typing in **Settings → Insertion → Method → Type**.

---

## Unsigned-app warnings on first launch

Prebuilt GitHub Release binaries are currently unsigned (free public CI does not yet have paid Apple Developer ID or Windows Authenticode certificates configured). You only need to approve the first launch once — or you can verify the SHA-256 checksum from `SHA256SUMS.txt` or build from source via [BUILDING.md](BUILDING.md).

### macOS Gatekeeper

- **macOS 15 (Sequoia) and newer:**
  1. Drag **Sayzap.app** from the `.dmg` into **Applications**.
  2. Double-click **Sayzap** once; macOS displays *"Sayzap can't be opened because Apple cannot check it for malicious software."* Click **Done**.
  3. Open **System Settings → Privacy & Security**, scroll down to **Security**, and click **Open Anyway** next to Sayzap.
  4. Authenticate with Touch ID / password and click **Open**.
- **macOS 13–14 (Ventura / Sonoma):**
  1. Right-click (or Control-click) **Sayzap.app** in **Applications** → **Open**.
  2. Click **Open** in the confirmation dialog.
- **Command-line alternative (if you already verified `SHA256SUMS.txt`):**
  ```sh
  xattr -dr com.apple.quarantine /Applications/Sayzap.app
  ```

### Windows SmartScreen

1. Double-click `Sayzap-Windows-x64-Setup.exe` (or `sayzap.exe` inside the portable `.zip`).
2. When **Windows protected your PC** appears, click **More info**.
3. Click **Run anyway**.

### Linux AppImage won't start (`dlopen(): error loading libfuse.so.2`)

AppImage runtime requires FUSE 2:
- **Ubuntu 24.04+ / Debian 13+:** `sudo apt install libfuse2t64`
- **Ubuntu 22.04 / Debian 12:** `sudo apt install libfuse2`
- **Fedora:** `sudo dnf install fuse-libs`
- **Arch Linux:** `sudo pacman -S fuse2`
- **Or run without FUSE:** `./Sayzap-Linux-x86_64.AppImage --appimage-extract-and-run` (or install the `.deb` package on Debian/Ubuntu).

---

## Permissions that didn't take

### macOS: Accessibility or Input Monitoring is checked, yet hotkeys or typing still don't work

Because unsigned / ad-hoc signed builds change code signature whenever you update or rebuild Sayzap, macOS's TCC database can hold onto an old entry that looks checked in System Settings but no longer matches the new binary.

**Fix:**
1. Quit Sayzap completely (menu bar icon → **Quit**).
2. Open **System Settings → Privacy & Security → Accessibility**.
3. Select **Sayzap** and click the **`−` (minus)** button to remove the stale entry (don't just toggle the switch).
4. Repeat in **System Settings → Privacy & Security → Input Monitoring** if Sayzap is listed there.
5. Re-launch Sayzap and grant permission again (or click `+` and add `/Applications/Sayzap.app`).

*(Advanced CLI reset: `tccutil reset Accessibility io.github.nearbycoder.sayzap`.)*

### macOS: "Secure Input is active" / dictation goes to clipboard instead of typing

A password prompt, login sheet, password manager (1Password, Bitwarden), or terminal with **Terminal → Secure Keyboard Entry** turned on prevents macOS from allowing any app to observe or inject keystrokes.

**Fix:** Click out of the password field, disable **Secure Keyboard Entry** in Terminal/iTerm2 if left on, or press `⌘V` to paste from the clipboard.

### Windows: Sayzap doesn't type into an Administrator window (e.g. elevated PowerShell, Task Manager)

Windows User Interface Privilege Isolation (UIPI) blocks a standard-privilege app from sending keystrokes to an elevated process. Sayzap detects this automatically, copies the text to your clipboard, and displays **"Copied — press Ctrl+V"**. If you routinely dictate into elevated terminals, either press `Ctrl+V` or run Sayzap elevated when needed.

### Microphone permission denied

- **macOS:** **System Settings → Privacy & Security → Microphone** → enable **Sayzap**, then restart Sayzap.
- **Windows:** **Settings → Privacy & security → Microphone** → turn on **Microphone access** and **Let desktop apps access your microphone**.
- **Linux:** Ensure your user is in the `audio` group (if using raw ALSA) or that PipeWire / PulseAudio is running (`pactl info` or `wpctl status`).

---

## Audio & microphone problems

- **HUD waveform stays completely flat:**
  1. Open **Settings → Audio → Microphone** and explicitly select your mic instead of **System default**.
  2. Check that your hardware mic mute switch or OS input gain isn't muted.
  3. On Linux with PipeWire, verify `pipewire-alsa` / `pipewire-pulse` is installed so `cpal` sees your default source (`arecord -l` / `wpctl status`).
- **HUD says "Didn't catch that":**
  - Silero VAD trimmed the clip because no speech exceeded the voice-activity threshold, or you released the push-to-talk key in under `180 ms`. Hold the key slightly before speaking and release right after finishing.
- **Bluetooth headset switches audio quality when dictating:**
  - Opening the Bluetooth microphone causes macOS/Windows/Linux to switch Bluetooth profiles from stereo A2DP to hands-free HFP/HSP. To keep crisp headphone playback, select your laptop's built-in mic or a USB mic in **Settings → Audio → Microphone**.

---

## Text insertion & display problems

- **Text drops characters or sends chat messages half-way through:**
  - Switch **Settings → Insertion → Method** to **Paste** (and keep **Restore clipboard** on).
- **Floating HUD appears on the wrong monitor or off-screen:**
  - Toggle **Settings → HUD position** between **Bottom** and **Top**. The HUD anchors to the active display's horizontal center.
- **Window looks blurry or unexpectedly scaled on multi-DPI Linux setups:**
  - Rune respects Wayland fractional scaling and X11 `Xft.dpi` / `GDK_SCALE`. Check `echo $WINIT_X11_SCALE_FACTOR` if overridden in your shell profile.

---

## Linux desktop & Wayland quirks

- **Push-to-talk key (`Right Ctrl`) doesn't trigger on Wayland:**
  - `org.freedesktop.portal.GlobalShortcuts` requires a modifier+key chord (like `Ctrl+Alt+Space`) rather than a lone modifier key. Use the **Toggle** shortcut (`Ctrl+Alt+Space`) on Wayland, or bind a chord in **Settings → Hotkeys**.
- **Wayland always says "Copied — press Ctrl+V" instead of typing directly:**
  - Your compositor either does not implement `org.freedesktop.portal.RemoteDesktop` or the one-time approval dialog was dismissed.
  - Check which portals are installed: `ls /usr/share/xdg-desktop-portal/portals/`.
  - On KDE Plasma, ensure `xdg-desktop-portal-kde` is installed; on GNOME, ensure `xdg-desktop-portal-gnome` is installed.
  - To re-trigger the one-time approval prompt, remove `~/.config/sayzap/remote-desktop-token` and restart Sayzap.
- **System tray icon missing on GNOME:**
  - Stock GNOME hides AppIndicator / StatusNotifier tray icons unless you enable the **AppIndicator and KStatusNotifierItem Support** GNOME Shell extension. You can still launch Sayzap's main window from your app launcher at any time.
- **Per-app style rules always use the Default style on Wayland:**
  - Standard Wayland compositors do not expose the active window's application ID to unprivileged clients, so Sayzap applies your **Default style** on Wayland (while per-app rules work automatically on X11, macOS, and Windows).

---

## GPU detection & CPU fallback

Sayzap accelerates Whisper and Qwen3.5 via **Metal** (macOS) and **Vulkan** (Windows / Linux).

- **Automatic CPU fallback:** If `sayzap-engine` crashes repeatedly while initializing or running on a buggy GPU driver, Sayzap automatically restarts the engine in CPU mode so dictation keeps working.
- **Manual CPU override:** Go to **Settings → Engine → GPU acceleration** and select **Off (CPU only)**.
- **Check what GPUs the engine sees:**
  ```sh
  # macOS
  /Applications/Sayzap.app/Contents/MacOS/sayzap-engine --devices

  # Linux (.deb)
  /opt/sayzap/sayzap-engine --devices
  ```
  ```powershell
  # Windows (installed)
  & "$env:LOCALAPPDATA\Programs\Sayzap\sayzap-engine.exe" --devices
  ```
- **Vulkan GPU not detected on Linux:** Install your vendor's Vulkan ICD (`mesa-vulkan-drivers` for AMD/Intel, or proprietary NVIDIA Vulkan driver) and verify `vulkaninfo --summary` lists your GPU.

---

## Logs & bug report checklist

### Where the logs are

Sayzap writes a rotating log file (`sayzap.log`, archived to `sayzap.1.log` at 2 MB). **Logs contain timings, device info, and errors only — never dictated text or audio.**

- **In the app:** Open **About → Show logs** to open the log folder directly.
- **macOS:** `~/Library/Logs/Sayzap/sayzap.log`
- **Windows (installed):** `%LOCALAPPDATA%\Sayzap\logs\sayzap.log`
- **Windows (portable):** `<app folder>\SayzapData\logs\sayzap.log`
- **Linux:** `~/.local/state/sayzap/sayzap.log`

To see live logs in a terminal when launching from the command line, set `SAYZAP_LOG_STDERR=1`:

```sh
SAYZAP_LOG_STDERR=1 /Applications/Sayzap.app/Contents/MacOS/sayzap
```

### What to include in a bug report

Open an issue using the [Bug report template](https://github.com/nearbycoder/sayzap/issues/new?template=bug_report.yml) and include:

1. **Sayzap version** (from **About**) and install method (`.dmg`, `Setup.exe`, portable `.zip`, AppImage, `.deb`, or built from source).
2. **OS & version**, CPU/RAM, GPU (`sayzap-engine --devices` output), and on Linux your **display server** (`echo $XDG_SESSION_TYPE`) and desktop environment.
3. **Selected Whisper & Qwen3.5 models** (and whether GPU acceleration is Auto or Off).
4. **Exact steps to reproduce**, including which target app had focus if it's an insertion problem.
5. **Relevant lines from `sayzap.log`** (and screenshots if it's a visual issue).
