# Media from the app team

The site renders tasteful placeholders until these files exist. Drop them in **exactly** these paths
and rebuild (`npm run build`) — the build detects them; there is no list to update.

Everything here is published as-is, so: no personal data, real names, emails or license keys in any
recording or screenshot (use the fake data below).

## 1. HUD recording — `public/media/demo/`

Shown in the home page's "Meet the app" section in a 16:9 frame (it plays muted and looped when
scrolled into view, with controls; it never autoplays for visitors who prefer reduced motion).

| File | Required | Spec |
| --- | --- | --- |
| `hud-demo.webm` | yes (this or the mp4) | **1600×900**, 30 fps, VP9, **6–10 s seamless loop**, no audio track, ≤ 1.5 MB |
| `hud-demo.mp4` | recommended (Safari fallback) | same content, H.264 High, yuv420p, `+faststart`, no audio, ≤ 2.5 MB |
| `hud-demo-poster.png` | recommended | 1600×900, a representative frame (HUD visible, mid-waveform), ≤ 300 KB |

What to record: the real floating HUD during one dictation — *listening* (live waveform) →
*transcribing* → *cleaning up* → text typed into an app — over a neutral or brand-gradient desktop,
HUD roughly centred, rendered by the app at 2× scale. Opaque background (no alpha needed).

Suggested encodes from a lossless capture (`capture.mov`):

```sh
ffmpeg -i capture.mov -vf "scale=1600:900:flags=lanczos,fps=30" -an -c:v libvpx-vp9 -b:v 0 -crf 34 -row-mt 1 public/media/demo/hud-demo.webm
ffmpeg -i capture.mov -vf "scale=1600:900:flags=lanczos,fps=30,format=yuv420p" -an -c:v libx264 -profile:v high -crf 24 -movflags +faststart public/media/demo/hud-demo.mp4
ffmpeg -ss 2.5 -i capture.mov -frames:v 1 -vf "scale=1600:900:flags=lanczos" public/media/demo/hud-demo-poster.png
```

## 2. App screenshots — `public/media/app/`

Shown in the "Meet the app" screen picker. The site shows the variant that matches the visitor's
theme (light/dark); if only one variant of a screen exists it's used for both. The build writes a
`.webp` twin next to each PNG automatically.

Naming: `<screen>-<light|dark>.png` with these six screens — **12 files** in total:

| Screen | Files | Shows |
| --- | --- | --- |
| `home` | `home-light.png`, `home-dark.png` | the main window as opened from the tray |
| `history` | `history-light.png`, `history-dark.png` | a few searchable past dictations (fake content) |
| `styles` | `styles-light.png`, `styles-dark.png` | per-app rules / rewrite modes (e.g. Slack → Chat, Mail → Email, VS Code → Code comment) |
| `models` | `models-light.png`, `models-dark.png` | the model picker with sizes |
| `license` | `license-light.png`, `license-dark.png` | the License screen (use a clearly fake/test key — never a real one) |
| `onboarding` | `onboarding-light.png`, `onboarding-dark.png` | the first-run permissions guide |

Spec for every screenshot:

- **PNG of the app window only** — no desktop, no OS drop shadow, square-cropped to the window edge.
- Captured at **2×** (Retina/HiDPI). **16:10 recommended, e.g. 2048×1280** (a 1024×640-pt window).
  Use the **same window size for all screens** so switching tabs doesn't jump.
- ≤ 700 KB each — run through `oxipng -o 4` or `pngquant --quality 80-95` before committing.
- Fake data only: names like "Maya", "Leo", "Priya Shah"; email `buyer@example.com`.

Display size on the site is up to ~620 CSS px wide; the 2× capture keeps it crisp on HiDPI screens.
