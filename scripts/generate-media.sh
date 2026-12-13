#!/usr/bin/env bash
# Regenerates all real-app documentation screenshots, HUD states, the animated workflow GIF,
# and the website's app media & HUD demo reel from sample data.
#
#   scripts/generate-media.sh [--skip-reel]
#
# Requirements: cargo, ffmpeg, node (with site/node_modules installed for sharp PNG optimization).
set -euo pipefail
cd "$(dirname "$0")/.."
ROOT=$(pwd)
SKIP_REEL=0
for arg in "$@"; do
  case "$arg" in
    --skip-reel) SKIP_REEL=1 ;;
    *) echo "unknown option: $arg"; exit 2 ;;
  esac
done

echo "==> Building sayzap with headless tooling"
cargo build --release -p sayzap --features tooling
BIN="$ROOT/target/release/sayzap"

DOCS_IMG="$ROOT/docs/images"
SITE_APP="$ROOT/site/public/media/app"
SITE_DEMO="$ROOT/site/public/media/demo"
mkdir -p "$DOCS_IMG" "$SITE_APP" "$SITE_DEMO"

SCENES=(
  home
  history
  styles
  vocabulary
  models
  settings
  about
  onboarding-welcome
  onboarding-accessibility
  onboarding-models
  onboarding-try
)

JOBS="${MEDIA_JOBS:-4}"
if ! [[ "$JOBS" =~ ^[1-9][0-9]*$ ]]; then
  JOBS=4
fi
pids=()
flush_snaps() {
  (( ${#pids[@]} > 0 )) || return 0
  local pid fail=0
  for pid in "${pids[@]}"; do
    wait "$pid" || fail=1
  done
  pids=()
  (( fail == 0 ))
}
run_snap() {
  "$BIN" "$@" >/dev/null &
  pids+=("$!")
  if (( ${#pids[@]} >= JOBS )); then
    flush_snaps
  fi
}

echo "==> Rendering app screens (light + dark, 960x700 @2x, jobs=$JOBS)"
for scene in "${SCENES[@]}"; do
  for theme in light dark; do
    run_snap --snap "$DOCS_IMG/$scene-$theme.png" --scene "$scene" --theme "$theme" --settle --scale 2 --size 960x700
  done
done

echo "==> Rendering floating HUD states (@2x)"
for hs in listening polishing done error locked clipboard; do
  run_snap --hud-preview --snap "$DOCS_IMG/hud-$hs.png" --scene "$hs" --at 2 --scale 2
done
flush_snaps

if [[ "$SKIP_REEL" -eq 0 ]]; then
  echo "==> Rendering HUD workflow demo reel"
  TMP_REEL=$(mktemp -d)
  trap 'rm -rf "$TMP_REEL"' EXIT
  "$BIN" --demo-reel --video "$TMP_REEL/reel.mov" --duration 9.4 --size 800x450 --scale 2 >/dev/null

  # Poster frame at t=3.6s (mid-speech with live partial text & active waveform)
  ffmpeg -y -loglevel error -ss 3.6 -i "$TMP_REEL/reel.mov" -vframes 1 "$SITE_DEMO/hud-demo-poster.png"
  cp "$SITE_DEMO/hud-demo-poster.png" "$DOCS_IMG/hero-workflow.png"

  # WebM (VP9) and MP4 (H.264) for the website
  ffmpeg -y -loglevel error -i "$TMP_REEL/reel.mov" -c:v libvpx-vp9 -crf 30 -b:v 0 -row-mt 1 -threads 0 -pix_fmt yuv420p -an "$SITE_DEMO/hud-demo.webm"
  ffmpeg -y -loglevel error -i "$TMP_REEL/reel.mov" -c:v libx264 -crf 22 -pix_fmt yuv420p -movflags +faststart -an "$SITE_DEMO/hud-demo.mp4"

  # Short animated GIF for GitHub README (800px wide, 15 fps, custom palette, ~1-2 MB)
  ffmpeg -y -loglevel error -i "$TMP_REEL/reel.mov" \
    -vf "fps=15,scale=800:-1:flags=lanczos,split[s0][s1];[s0]palettegen=max_colors=128:stats_mode=diff[p];[s1][p]paletteuse=dither=bayer:bayer_scale=3" \
    -loop 0 "$DOCS_IMG/sayzap-workflow.gif"
fi

echo "==> Optimizing PNGs (target <= 300 KB each)"
if [[ -d "$ROOT/site/node_modules/sharp" ]]; then
  EXTRA_PNG=""
  if [[ "$SKIP_REEL" -eq 0 && -f "$SITE_DEMO/hud-demo-poster.png" ]]; then
    EXTRA_PNG="$SITE_DEMO/hud-demo-poster.png"
  fi
  (cd "$ROOT/site" && node --input-type=module - "$DOCS_IMG" "$EXTRA_PNG" <<'EOF'
import sharp from 'sharp';
import { readdirSync, statSync, writeFileSync } from 'node:fs';
import { readFile } from 'node:fs/promises';
import { join } from 'node:path';

const dir = process.argv[2];
const extra = process.argv[3];
const files = readdirSync(dir)
  .filter((f) => f.endsWith('.png') && !f.startsWith('social-preview'))
  .sort()
  .map((f) => join(dir, f));
if (extra) files.push(extra);

const concurrency = Math.min(4, files.length || 1);
const results = new Array(files.length);
let nextIdx = 0;

async function worker() {
  while (true) {
    const idx = nextIdx++;
    if (idx >= files.length) return;
    const file = files[idx];
    const input = await readFile(file);
    const before = input.length;
    let buf = await sharp(input).png({ compressionLevel: 9, palette: true, quality: 92, effort: 8 }).toBuffer();
    if (buf.length > 290 * 1024) {
      const meta = await sharp(input).metadata();
      if (meta.width && meta.width > 1440) {
        buf = await sharp(input).resize(1440).png({ compressionLevel: 9, palette: true, quality: 90, effort: 8 }).toBuffer();
      }
    }
    if (buf.length < before) {
      writeFileSync(file, buf);
    }
    const after = statSync(file).size;
    results[idx] = `  ${file.split('/').pop().padEnd(38)} ${(before/1024).toFixed(0)} KB -> ${(after/1024).toFixed(0)} KB`;
  }
}

await Promise.all(Array.from({ length: concurrency }, worker));
for (const line of results) console.log(line);
EOF
  )
fi

echo "==> Syncing shared screenshots to site/public/media/app/"
rm -f "$SITE_APP"/*.png
for name in home history styles vocabulary models settings about; do
  cp "$DOCS_IMG/$name-light.png" "$SITE_APP/$name-light.png"
  cp "$DOCS_IMG/$name-dark.png" "$SITE_APP/$name-dark.png"
done
# The tour uses onboarding-{light,dark}.png (mapped to onboarding-welcome).
cp "$DOCS_IMG/onboarding-welcome-light.png" "$SITE_APP/onboarding-light.png"
cp "$DOCS_IMG/onboarding-welcome-dark.png" "$SITE_APP/onboarding-dark.png"

if [[ -d "$ROOT/site/node_modules/satori" ]]; then
  echo "==> Regenerating GitHub social preview (1280x640)"
  (cd "$ROOT/site" && npm run social-preview)
fi

echo "==> Done! Generated media:"
ls -lh "$DOCS_IMG" | head -35
