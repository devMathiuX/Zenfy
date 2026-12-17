#!/usr/bin/env bash
# Copies the release APKs to $1 with release names, signing them when the
# keystore secrets are set (Release workflow). The keystore only exists in the
# runner's temp folder for the length of this script.
set -euo pipefail
out="$1"
mkdir -p "$out"
version="${GITHUB_REF_NAME:-dev}"
tools=$(ls -d "$ANDROID_HOME"/build-tools/* | sort -V | tail -n 1)
keystore=""
if [ -n "${KEYSTORE_B64:-}" ]; then
  keystore="$RUNNER_TEMP/zenfy-release.jks"
  trap 'rm -f "$keystore" "$RUNNER_TEMP/aligned.apk"' EXIT
  printf '%s' "$KEYSTORE_B64" | base64 -d > "$keystore"
fi
find app/src-tauri/gen/android/app/build/outputs/apk -name '*release*.apk' -print0 |
  while IFS= read -r -d '' apk; do
    abi=$(basename "$(dirname "$(dirname "$apk")")") # .../apk/<abi>/release/x.apk
    if [ -n "$keystore" ]; then
      "$tools/zipalign" -p -f 4 "$apk" "$RUNNER_TEMP/aligned.apk"
      "$tools/apksigner" sign --v4-signing-enabled false --ks "$keystore" --ks-pass env:KEYSTORE_PASSWORD \
        --ks-key-alias "$KEY_ALIAS" --key-pass env:KEY_PASSWORD \
        --out "$out/zenfy-$version-android-$abi.apk" "$RUNNER_TEMP/aligned.apk"
      "$tools/apksigner" verify "$out/zenfy-$version-android-$abi.apk"
    else
      cp "$apk" "$out/zenfy-$version-android-$abi-unsigned.apk"
    fi
  done
ls -la "$out"
