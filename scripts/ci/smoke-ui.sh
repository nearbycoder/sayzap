#!/usr/bin/env bash
# Renders key screens headlessly (light and dark) with the real views; fails on empty output.
#   scripts/ci/smoke-ui.sh <sayzap binary built with --features tooling> <out dir>
set -euo pipefail
bin="$1"; out="$2"; mkdir -p "$out"
for scene in home onboarding-welcome onboarding-models history models license-trial license-licensed settings; do
  for theme in light dark; do
    "$bin" --snap "$out/$scene-$theme.png" --scene "$scene" --theme "$theme" --settle --scale 1
    [[ -s "$out/$scene-$theme.png" ]] || { echo "FAIL: $scene ($theme) rendered nothing"; exit 1; }
  done
done
"$bin" --tree "$out/home-tree.json" --scene home
grep -q '"Start dictation"' "$out/home-tree.json" || { echo "FAIL: element tree lacks the Start button"; exit 1; }
"$bin" --hud-preview --snap "$out/hud-listening.png" --scene listening --at 2 --scale 1
ls -la "$out"
echo "UI smoke test passed"
