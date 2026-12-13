#!/usr/bin/env bash
# Under Xvfb: types into a real xterm with Sayzap's XTest path and checks the text arrived.
set -euo pipefail
out=$(mktemp "${TMPDIR:-/tmp}/sayzap-typed.XXXXXX")
term=""
cleanup() {
  if [[ -n "$term" ]]; then kill "$term" 2>/dev/null || true; fi
  rm -f "$out"
}
trap cleanup EXIT
cargo build -q --release -p sayzap-platform --example type_text
LC_ALL=C.UTF-8 xterm -u8 -geometry 80x10+0+0 -e "cat > '$out'" &
term=$!
sleep 2
wid=$(timeout 30 xdotool search --sync --onlyvisible --class xterm | head -1 || true)
[[ -n "$wid" ]] || { echo "FAIL: xterm window did not appear within 30s"; exit 1; }
timeout 15 xdotool windowactivate --sync "$wid" 2>/dev/null || timeout 15 xdotool windowfocus --sync "$wid"
sleep 0.5
target/release/examples/type_text type "Hello from Sayzap, café 42.
"
sleep 1
kill "$term" 2>/dev/null || true
wait "$term" 2>/dev/null || true
term=""
echo "typed: $(cat "$out" 2>/dev/null)"
grep -q "Hello from Sayzap, café 42." "$out" || { echo "FAIL: text didn't arrive"; exit 1; }
echo "X11 typing smoke test passed"
