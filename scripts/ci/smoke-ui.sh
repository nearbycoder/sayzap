#!/usr/bin/env bash
# Renders every app screen headlessly across themes, sizes, and DPI scales, plus all HUD states.
# Used both by CI (Linux lavapipe, Windows WARP, macOS Metal) and locally.
#
#   scripts/ci/smoke-ui.sh <sayzap binary built with --features tooling> <out dir>
set -euo pipefail
bin="$1"; out="$2"; mkdir -p "$out"

jobs="${SMOKE_UI_JOBS:-4}"
if ! [[ "$jobs" =~ ^[1-9][0-9]*$ ]]; then
  jobs=4
fi

pids=()
files=()
labels=()
fail=0

flush_batch() {
  local i
  for (( i = 0; i < ${#pids[@]}; i++ )); do
    if ! wait "${pids[$i]}"; then
      echo "FAIL: ${labels[$i]} exited with an error"
      fail=1
    elif [[ ! -s "${files[$i]}" ]]; then
      echo "FAIL: ${labels[$i]} rendered nothing"
      fail=1
    fi
  done
  pids=()
  files=()
  labels=()
}

run_snap() {
  local file="$1" label="$2"
  shift 2
  "$bin" "$@" &
  pids+=("$!")
  files+=("$file")
  labels+=("$label")
  if (( ${#pids[@]} >= jobs )); then
    flush_batch
  fi
}

# Core screens in light & dark at typical laptop size (960x700 @2x)
for scene in home history styles vocabulary models settings about onboarding-welcome onboarding-models; do
  for theme in light dark; do
    run_snap "$out/$scene-$theme.png" "$scene ($theme)" \
      --snap "$out/$scene-$theme.png" --scene "$scene" --theme "$theme" --settle --scale 2 --size 960x700
  done
done

# Smallest supported size (780x560 @1x) and large display (1440x900 @1x)
for scene in home styles models settings; do
  run_snap "$out/$scene-780-1x.png" "$scene (780x560 @1x)" \
    --snap "$out/$scene-780-1x.png" --scene "$scene" --theme light --settle --scale 1 --size 780x560
  run_snap "$out/$scene-1440-dark-1x.png" "$scene (1440x900 @1x)" \
    --snap "$out/$scene-1440-dark-1x.png" --scene "$scene" --theme dark --settle --scale 1 --size 1440x900
done

# Floating HUD states (@2x)
for hs in listening polishing done error; do
  run_snap "$out/hud-$hs.png" "HUD $hs" \
    --hud-preview --snap "$out/hud-$hs.png" --scene "$hs" --at 2 --scale 2
done

flush_batch
if (( fail != 0 )); then
  exit 1
fi

# Element tree check
"$bin" --tree "$out/home-tree.json" --scene home
grep -q '"Start dictation"' "$out/home-tree.json" || { echo "FAIL: element tree lacks the Start button"; exit 1; }
if grep -qiE 'buy sayzap|free trial|license key|\$49|\$69' "$out/home-tree.json"; then
  echo "FAIL: element tree contains leftover paywall text"
  exit 1
fi

ls -la "$out"
echo "UI smoke test passed"
