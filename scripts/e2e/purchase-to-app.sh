#!/usr/bin/env bash
# The whole purchase, end to end on this Mac, against mocks:
#   stripe-mock (4330) + license service in mock mode (4340) + the built site (4322)
#   → headless Chrome buys on /buy/ (simulated payment → signed webhook → key)
#   → the success page shows the key and the sayzap://activate link
#   → macOS hands the link to the real (test-build) app, which verifies the key offline and unlocks.
#
#   scripts/e2e/purchase-to-app.sh [path/to/Sayzap.app]
#
# Uses a throwaway SAYZAP_HOME, so your own settings and license are untouched.
set -euo pipefail
set -m   # each background job gets its own process group, so cleanup can stop the whole tree
ROOT=$(cd "$(dirname "$0")/../.." && pwd)
APP=${1:-$ROOT/packaging/out/Sayzap.app}
WORK=$(mktemp -d "${TMPDIR:-/tmp}/sayzap-e2e.XXXXXX")
PIDS=()
cleanup() {
  [[ -n "${APP_PID:-}" ]] && kill "$APP_PID" 2>/dev/null || true
  for p in "${PIDS[@]:-}"; do [[ -n "$p" ]] && kill -- "-$p" 2>/dev/null || true; done
  sleep 1
  for p in "${PIDS[@]:-}"; do [[ -n "$p" ]] && kill -9 -- "-$p" 2>/dev/null || true; done
  # Astro's CLI re-spawns itself in its own process group; stop this checkout's preview by name.
  pkill -9 -f "$ROOT/site/node_modules/astro/bin/astro.mjs preview --port 4322" 2>/dev/null || true
}
trap cleanup EXIT
wait_port() { for _ in $(seq 1 60); do nc -z 127.0.0.1 "$1" 2>/dev/null && return 0; sleep 0.5; done; echo "nothing on port $1"; exit 1; }

[[ -d "$APP" ]] || { echo "no app at $APP (build it with packaging/macos/package.sh)"; exit 1; }
if pgrep -x sayzap >/dev/null; then echo "Quit the running Sayzap first (the link would go to it)."; exit 1; fi
for port in 4322 4330 4340; do
  if nc -z 127.0.0.1 "$port" 2>/dev/null || nc -z ::1 "$port" 2>/dev/null; then echo "port $port is busy; stop whatever runs there first"; exit 1; fi
done

echo "1. stripe-mock and the license service (mock mode)"
(cd "$ROOT/service" && exec node scripts/mock.ts >"$WORK/stripe-mock.log" 2>&1) & PIDS+=($!)
wait_port 4330
(cd "$ROOT/service" && STORE_PATH=:memory: exec node --env-file=.env.example src/node.ts >"$WORK/service.log" 2>&1) & PIDS+=($!)
wait_port 4340

echo "2. the site, pointed at the local service"
(cd "$ROOT/site" && SITE_ORIGIN=http://localhost:4322 PUBLIC_API_BASE=http://localhost:4340 npm run -s build >"$WORK/site-build.log" 2>&1)
(cd "$ROOT/site" && exec node "$ROOT/site/node_modules/astro/bin/astro.mjs" preview --port 4322 --host 127.0.0.1 >"$WORK/site.log" 2>&1) & PIDS+=($!)
wait_port 4322

echo "3. buying in headless Chrome"
RESULT=$(cd "$ROOT/site" && node scripts/e2e-purchase.mjs --base http://localhost:4322/sayzap-site/)
KEY=$(echo "$RESULT" | python3 -c 'import json,sys; print(json.load(sys.stdin)["key"])')
LINK=$(echo "$RESULT" | python3 -c 'import json,sys; print(json.load(sys.stdin)["link"])')
grep -q "license_issued" "$WORK/service.log" && echo "  service log: license_issued"
grep -q "webhook" "$WORK/service.log" && echo "  service log: webhook handled ($(grep -c webhook "$WORK/service.log") lines)"

echo "4. launching the app (fresh trial) and opening the link"
mkdir -p "$WORK/home"
SAYZAP_HOME="$WORK/home" "$APP/Contents/MacOS/sayzap" >"$WORK/app.log" 2>&1 & APP_PID=$!
sleep 4
open -a "$APP" "$LINK"

echo "5. waiting for the app to activate"
for _ in $(seq 1 40); do
  if [[ -f "$WORK/home/config/license.json" ]] && grep -q "${KEY:0:24}" "$WORK/home/config/license.json"; then
    echo "  license.json written with the purchased key"
    grep -h "licen" "$WORK"/home/logs/*.log 2>/dev/null | tail -3 | sed 's/^/  app log: /'
    echo "PASS: checkout page → webhook → signed key → deep link → app unlocked"
    exit 0
  fi
  sleep 0.5
done
echo "FAIL: the app didn't store the license"; tail -20 "$WORK"/home/logs/*.log 2>/dev/null; exit 1
