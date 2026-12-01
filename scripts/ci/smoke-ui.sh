#!/usr/bin/env bash
# Renders every app screen headlessly across themes, sizes, and DPI scales, plus all HUD states.
# Used both by CI (Linux lavapipe, Windows WARP, macOS Metal) and locally.
#
#   scripts/ci/smoke-ui.sh <sayzap binary built with --features tooling> <out dir>
set -euo pipefail
bin="$1"; out="$2"; mkdir -p "$out"

# Core screens in light & dark at typical laptop size (960x700 @2x)
for scene in home history styles vocabulary models settings about onboarding-welcome onboarding-models; do
  for theme in light dark; do
    "$bin" --snap "$out/$scene-$theme.png" --scene "$scene" --theme "$theme" --settle --scale 2 --size 960x700
    [[ -s "$out/$scene-$theme.png" ]] || { echo "FAIL: $scene ($theme) rendered nothing"; exit 1; }
  done
done

# Smallest supported size (780x560 @1x) and large display (1440x900 @1x)
for scene in home styles models settings; do
  "$bin" --snap "$out/$scene-780-1x.png" --scene "$scene" --theme light --settle --scale 1 --size 780x560
  [[ -s "$out/$scene-780-1x.png" ]] || { echo "FAIL: $scene (780x560 @1x) rendered nothing"; exit 1; }
  "$bin" --snap "$out/$scene-1440-dark-1x.png" --scene "$scene" --theme dark --settle --scale 1 --size 1440x900
  [[ -s "$out/$scene-1440-dark-1x.png" ]] || { echo "FAIL: $scene (1440x900 @1x) rendered nothing"; exit 1; }
done

# Element tree check
"$bin" --tree "$out/home-tree.json" --scene home
grep -q '"Start dictation"' "$out/home-tree.json" || { echo "FAIL: element tree lacks the Start button"; exit 1; }
if grep -qiE 'buy sayzap|free trial|license key|\$49|\$69' "$out/home-tree.json"; then
  echo "FAIL: element tree contains leftover paywall text"
  exit 1
fi

# Floating HUD states (@2x)
for hs in listening polishing done error; do
  "$bin" --hud-preview --snap "$out/hud-$hs.png" --scene "$hs" --at 2 --scale 2
  [[ -s "$out/hud-$hs.png" ]] || { echo "FAIL: HUD $hs rendered nothing"; exit 1; }
done

ls -la "$out"
echo "UI smoke test passed"
