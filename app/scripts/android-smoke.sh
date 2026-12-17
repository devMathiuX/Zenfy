#!/usr/bin/env bash
# Installs the x86_64 debug APK on a running emulator, starts it and checks
# that it stays up and shows the UI. Used by .github/workflows/android.yml.
set -euo pipefail
apk=$(find app/src-tauri/gen/android/app/build/outputs/apk -name '*debug*.apk' | head -n 1)
mkdir -p smoke
# -g grants runtime permissions (notifications) so the screenshot shows the app.
adb install -r -g "$apk"
adb logcat -c
adb shell am start -W -n app.zenfy/.MainActivity | tee smoke/am-start.txt
sleep 25
adb logcat -d > smoke/logcat.txt
adb exec-out screencap -p > smoke/screen.png
adb shell uiautomator dump /sdcard/ui.xml > /dev/null && adb pull /sdcard/ui.xml smoke/ui.xml > /dev/null || true
adb shell dumpsys meminfo app.zenfy > smoke/meminfo.txt || true

pid=$(adb shell pidof app.zenfy || true)
if [ -z "$pid" ]; then
  echo "Zenfy is not running after 25 s"
  grep -E "FATAL|panicked|AndroidRuntime" smoke/logcat.txt | head -n 40 || true
  exit 1
fi
# Only Zenfy's own crashes count: system apps on the emulator image crash too.
if grep -E "Process: app\.zenfy|panicked at" smoke/logcat.txt; then
  echo "Zenfy crashed or panicked (see smoke/logcat.txt)"
  exit 1
fi
echo "Zenfy running (pid $pid), launch measured by am start:"
grep -E "TotalTime|WaitTime" smoke/am-start.txt || true
grep -E "TOTAL PSS|TOTAL RSS|TOTAL:" smoke/meminfo.txt | head -n 3 || true
# The page title and nav labels are in the accessibility tree once the
# webview has rendered the Svelte app.
if grep -qiE "Nearby|Cerca" smoke/ui.xml 2>/dev/null; then
  echo "UI rendered"
else
  echo "UI text not found in the accessibility dump; see smoke/screen.png"
fi
