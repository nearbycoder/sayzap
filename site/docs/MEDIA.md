# Shared app media

This directory holds real captures from the Sayzap desktop app, regenerated in one command from the repo root:

```sh
./scripts/generate-media.sh
```

Everything here uses fictional sample data only — never real personal data or notifications.

## 1. HUD demo video — `public/media/demo/`

Rendered straight from Sayzap's headless demo reel (`sayzap --demo-reel`) and displayed in the home page's **Meet the app** section:

- `hud-demo.webm` (1600×900, 30 fps, VP9, silent seamless loop)
- `hud-demo.mp4` (1600×900, 30 fps, H.264 High, `+faststart`, Safari fallback)
- `hud-demo-poster.png` (1600×900 representative frame)

## 2. App screenshots — `public/media/app/`

Shared with `docs/images/`. Every screen has light and dark variants (`<screen>-light.png`, `<screen>-dark.png`) rendered at `960×700 @2x` (`1920×1400`) and optimized under 300 KB. The Astro build automatically creates `.webp` twins alongside each PNG.

Screens: `home`, `history`, `styles`, `vocabulary`, `models`, `settings`, `about`, `onboarding`.
