#!/usr/bin/env bash
# Smoke test for a packaged engine: lists devices, then transcribes synthesized speech with the
# Whisper base model (checksum-verified) and checks the words came through.
#   scripts/ci/smoke-engine.sh <dir containing sayzap-engine>
set -euo pipefail
WHISPER_BASE_URL="${WHISPER_BASE_URL:-https://huggingface.co/ggerganov/whisper.cpp/resolve/5359861c739e955e79d9a303bcbc70fb988958b1/ggml-base-q5_1.bin}"
WHISPER_BASE_SHA256="${WHISPER_BASE_SHA256:-422f1ae452ade6f30a004d7e5c6a43195e4433bc370bf23fac9cc591f01a8898}"
dir="$1"
exe="$dir/sayzap-engine"; [[ -f "$exe.exe" ]] && exe="$exe.exe"
tmp="${RUNNER_TEMP:-/tmp}"
# Git Bash on Windows: use a POSIX path (RUNNER_TEMP is D:\a\_temp).
command -v cygpath >/dev/null 2>&1 && tmp=$(cygpath -u "$tmp")
work="$tmp/sayzap-smoke"; mkdir -p "$work"
phrase="Please move the meeting to Thursday afternoon."
wav="$work/clip.wav"
case "$(uname -s)" in
  Darwin) say -o "$work/clip.aiff" "$phrase" && afconvert -f WAVE -d LEI16@16000 -c 1 "$work/clip.aiff" "$wav" ;;
  Linux) espeak-ng -s 150 -w "$wav" "$phrase" ;;
  *) powershell.exe -NoProfile -Command "Add-Type -AssemblyName System.Speech; \$s = New-Object System.Speech.Synthesis.SpeechSynthesizer; \$s.SetOutputToWaveFile('$(cygpath -w "$wav")'); \$s.Speak('$phrase'); \$s.Dispose()" ;;
esac
cache_dir="${SAYZAP_SMOKE_CACHE:-$work}"
mkdir -p "$cache_dir"
model="$cache_dir/ggml-base-q5_1.bin"
if [[ ! -f "$model" ]]; then
  curl -fsSL --retry 3 --retry-delay 2 -o "$model.part" "$WHISPER_BASE_URL"
  mv "$model.part" "$model"
fi
# Hash from stdin: with a file argument, sha256sum escapes some paths and prefixes the hash with "\".
sum=$( (sha256sum < "$model" 2>/dev/null || shasum -a 256 < "$model") | cut -d' ' -f1)
[[ "$sum" == "$WHISPER_BASE_SHA256" ]] || { echo "model checksum mismatch: $sum"; exit 1; }
echo "== devices"
dev=$("$exe" --devices 2>&1) && st=0 || st=$?
echo "$dev" | grep -Ev '^(ggml_|load_backend)' || true
[[ $st == 0 ]] || { echo "FAIL: the engine didn't start (exit status $st; on Windows 3221225781 = a DLL is missing, 3221225785 = a DLL is too old)"; exit 1; }
transcribe() {
  local o s
  o=$("$exe" --transcribe "$wav" --model "$model" "$@" 2>&1) && s=0 || s=$?
  echo "$o" | grep -Ev '^(ggml_|whisper_|load_backend|\[whisper\])' || true
  [[ $s == 0 ]] || echo "(engine exited with status $s)"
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
