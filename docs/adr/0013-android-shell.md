# 0013. Android: same Tauri app, app-private receive folder, Kotlin in the app module

- **Status:** Accepted
- **Date:** 2026-12-17
- **Deciders:** Claude (the owner asked not to wait on decisions)

## Context

Phase 3 brings Zenfy to Android (min SDK 26, split APKs per ABI, ≤ 15 MB).
Tauri 2 builds the same Rust core and Svelte UI for Android, with a generated
Gradle project in `app/src-tauri/gen/android`. Three things needed a choice:

1. **Identifier.** The desktop used `app.zenfy.desktop`, which would also become
   the Android package name.
2. **Where received files go.** Android 8–9 need a storage permission to write
   to shared Downloads, Android 10 blocks plain file writes there, and
   Android 11+ allows them only for some folders. The receiver also needs a
   real file it can append to and rename (`.zenfy-part`, resume).
3. **Where the Kotlin code lives.** The spec asks for a Kotlin layer for the
   multicast lock, a foreground service, the share target and MediaStore.

## Decision

1. We use one identifier, `app.zenfy`, on every platform. Nothing has been
   released, so no installed data moves.
2. Received files go to the app's own storage (`app_local_data_dir/received`),
   which needs no permission on any version. A later step copies finished
   files to the shared `Downloads/Zenfy` folder through MediaStore, which works
   on every supported version without a storage permission on Android 10+.
3. Kotlin code lives in the generated app module (`gen/android`), which we
   commit. The multicast lock is held by `MainActivity` for now. When Rust needs
   to call Kotlin (foreground service, MediaStore), we will add a small local
   Tauri plugin for that bridge.

The tray and close-to-tray are desktop only (`cfg(desktop)`); the tray-icon
feature of `tauri` is only enabled for desktop targets.

## Alternatives considered

- **Write straight to shared Downloads.** Needs `WRITE_EXTERNAL_STORAGE` on 8–9
  and `requestLegacyExternalStorage` on 10, and breaks on later versions.
- **Storage Access Framework folder picker on first run.** Works everywhere but
  adds a step before the first transfer. Can be offered later as a setting.
- **Separate Tauri plugin crate from the start.** More structure than the first
  step needs; the plugin comes when there is a Rust ↔ Kotlin call to make.

## Consequences

- Until the MediaStore step lands, received files are only visible from the
  app itself (and Android's file manager under the app's folder).
- `gen/android` is now source: keep it formatted and review it like code. The
  `generated/` subfolders and `tauri.properties` stay ignored.
- Release APKs are unsigned. No signing key is stored in the repository; release
  signing comes in Phase 5 through CI secrets.
- The emulator smoke test can only show the app starts and renders. The
  emulator's NAT network can't test discovery; that needs a real device.
