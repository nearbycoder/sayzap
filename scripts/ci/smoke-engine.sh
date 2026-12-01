#!/usr/bin/env bash
# Smoke test for a packaged engine: lists devices, then transcribes synthesized speech with the
# Whisper base model (checksum-verified) and checks the words came through.
#   scripts/ci/smoke-engine.sh <dir containing sayzap-engine>
set -euo pipefail
dir="$1"
exe="$dir/sayzap-engine"; [[ -f "$exe.exe" ]] && exe="$exe.exe"
work="${RUNNER_TEMP:-/tmp}/sayzap-smoke"; mkdir -p "$work"
phrase="Please move the meeting to Thursday afternoon."
wav="$work/clip.wav"
case "$(uname -s)" in
  Darwin) say -o "$work/clip.aiff" "$phrase" && afconvert -f WAVE -d LEI16@16000 -c 1 "$work/clip.aiff" "$wav" ;;
  Linux) espeak-ng -s 150 -w "$wav" "$phrase" ;;
  *) powershell.exe -NoProfile -Command "Add-Type -AssemblyName System.Speech; \$s = New-Object System.Speech.Synthesis.SpeechSynthesizer; \$s.SetOutputToWaveFile('$(cygpath -w "$wav")'); \$s.Speak('$phrase'); \$s.Dispose()" ;;
esac
model="$work/ggml-base-q5_1.bin"
if [[ ! -f "$model" ]]; then curl -fsSL -o "$model" "$WHISPER_BASE_URL"; fi
sum=$( (sha256sum "$model" 2>/dev/null || shasum -a 256 "$model") | cut -d' ' -f1)
[[ "$sum" == "$WHISPER_BASE_SHA256" ]] || { echo "model checksum mismatch: $sum"; exit 1; }
echo "== devices"; "$exe" --devices 2>&1 | grep -Ev '^(ggml_|load_backend)' || true
transcribe() {
  "$exe" --transcribe "$wav" --model "$model" "$@" 2>&1 | grep -Ev '^(ggml_|whisper_|load_backend|\[whisper\])' || true
}
heard() { echo "$1" | grep -qi "meeting" && echo "$1" | grep -qi "thursday"; }
echo "== transcribe (default device)"
out=$(transcribe); echo "$out"
if ! heard "$out"; then
  # CI runners have no real GPU (a virtual Metal device on macOS); the CPU path must still work.
  echo "== default device didn't produce the phrase; transcribing on the CPU"
  out=$(transcribe --cpu); echo "$out"
  heard "$out" || { echo "FAIL: transcript is missing 'meeting'/'Thursday'"; exit 1; }
  echo "::warning::GPU transcription failed on this runner; the CPU path passed"
fi
echo "engine smoke test passed"
