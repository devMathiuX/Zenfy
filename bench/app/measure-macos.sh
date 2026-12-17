#!/usr/bin/env bash
# Starts the built Zenfy app on macOS and reports idle memory and CPU for the
# app and its WebKit processes. Used by .github/workflows/app-bundles.yml.
set -euo pipefail
app="$1" # path to Zenfy.app

start=$(python3 -c 'import time; print(time.time())')
open -n "$app"
# Time until the app reports a window to the window server.
window_ms=""
for _ in $(seq 1 1000); do
  if osascript -e 'tell application "System Events" to count windows of process "zenfy-app"' 2>/dev/null | grep -qv '^0$'; then
    window_ms=$(python3 -c "import time; print(int((time.time() - $start) * 1000))")
    break
  fi
  sleep 0.02
done
sleep 8

pids=$(pgrep -f 'zenfy-app|com.apple.WebKit' || true)
rss_kb=0
for p in $pids; do
  r=$(ps -o rss= -p "$p" 2>/dev/null || echo 0)
  rss_kb=$((rss_kb + r))
done
app_pid=$(pgrep -n -f 'Zenfy.app/Contents/MacOS/zenfy-app' || pgrep -n -x zenfy-app || true)
app_kb=0
if [ -n "$app_pid" ]; then
  app_kb=$(ps -o rss= -p "$app_pid" | tr -d ' ')
fi
cpu=$(ps -o %cpu= -p "$(echo $pids | tr ' ' ',')" 2>/dev/null | awk '{s+=$1} END {print s+0}')

echo "| Launch to window | ${window_ms:-not detected} ms |"
echo "| Idle memory, Zenfy process only, RSS (budget 60 MB, ADR 0012) | $((app_kb / 1024)) MiB |"
echo "| Idle memory, RSS (app + WebKit) | $((rss_kb / 1024)) MiB |"
echo "| Idle CPU (ps snapshot) | ${cpu} % |"
pkill -f zenfy-app || true
