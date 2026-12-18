#!/usr/bin/env bash
# Boots an iPhone simulator, installs the debug .app, starts it and checks it
# stays up. Used by .github/workflows/ios.yml.
set -euo pipefail
mkdir -p smoke
app=$(find app/src-tauri/gen/apple/build -name '*.app' -path '*iphonesimulator*' | head -n 1)
if [ -z "$app" ]; then
  app=$(find app/src-tauri/gen/apple -name 'Zenfy.app' | head -n 1)
fi
echo "App: $app"
# The local network prompt and the Files app folder depend on these keys.
for key in NSLocalNetworkUsageDescription NSBonjourServices UIFileSharingEnabled; do
  plutil -extract "$key" raw -o - "$app/Info.plist" > /dev/null || { echo "Info.plist lacks $key"; exit 1; }
done
device=$(xcrun simctl list devices available -j \
  | python3 -c 'import json,sys; d=json.load(sys.stdin)["devices"]; print(next(x["udid"] for k,v in d.items() if "iOS" in k for x in v if x["name"].startswith("iPhone")))')
xcrun simctl boot "$device"
xcrun simctl bootstatus "$device" -b
xcrun simctl install "$device" "$app"
# A long-running peer on the Mac, like Zenfy on a PC that stays open. It uses
# mdns-sd, as Android and Windows do. The app announces only through Bonjour
# (ADR 0018), so this shows what other devices see of an iPhone.
zenfy=target/release/zenfy
watch_pid=
if [ -x "$zenfy" ]; then
  "$zenfy" --data-dir "${RUNNER_TEMP:-/tmp}/zenfy-watch" --name "Mac watcher" \
    peers --watch --wait 240 > smoke/watch.txt 2>&1 &
  watch_pid=$!
fi
start=$(python3 -c 'import time; print(time.time())')
xcrun simctl launch --console-pty "$device" app.zenfy > smoke/console.txt 2>&1 &
sleep 25
xcrun simctl io "$device" screenshot smoke/screen.png
if ! xcrun simctl spawn "$device" launchctl list | grep -q app.zenfy; then
  echo "Zenfy is not running after 25 s"
  tail -n 60 smoke/console.txt || true
  exit 1
fi
if grep -E "panicked at" smoke/console.txt; then
  echo "Panic in console"
  exit 1
fi
# Discovery: the app publishes _zenfy._udp through Bonjour (ADR 0018).
# The simulator shares the Mac's mDNS responder, so the Mac can browse it.
dns-sd -B _zenfy._udp local. > smoke/dns-sd-browse.txt 2>&1 &
browse=$!
sleep 5
kill "$browse" || true
cat smoke/dns-sd-browse.txt
xcrun simctl spawn "$device" log show --last 3m --style compact \
  --predicate 'eventMessage CONTAINS[c] "zenfy" OR eventMessage CONTAINS[c] "bonjour"' \
  > smoke/log.txt 2>&1 || true
grep -i "bonjour" smoke/log.txt || echo "No Bonjour lines in the simulator log"
# Background and foreground the app, then restart it, as the owner does on a
# phone. The watcher should lose and find the iPhone each time.
if [ -n "$watch_pid" ]; then
  echo "== $(date +%T) app to background"; xcrun simctl launch "$device" com.apple.Preferences > /dev/null
  sleep 20
  echo "== $(date +%T) app to foreground"; xcrun simctl launch "$device" app.zenfy > /dev/null
  sleep 25
  echo "== $(date +%T) app restart"; xcrun simctl terminate "$device" app.zenfy || true
  sleep 3
  xcrun simctl launch "$device" app.zenfy > /dev/null
  sleep 25
  kill "$watch_pid" || true
  echo "== Mac watcher saw:"
  cat smoke/watch.txt
  found=$(grep -c " found " smoke/watch.txt || true)
  lost=$(grep -c " lost " smoke/watch.txt || true)
  echo "found lines: $found, lost lines: $lost"
  [ "$found" -gt 0 ] || echo "::warning::The Mac peer never saw the simulator app"
  xcrun simctl spawn "$device" log show --last 3m --style compact \
    --predicate 'eventMessage CONTAINS[c] "bonjour"' > smoke/log-cycle.txt 2>&1 || true
  grep -i "zenfy" smoke/log-cycle.txt || true
fi
echo "Zenfy running on the simulator (started $(python3 -c "import time; print(round(time.time() - $start))") s ago)"
