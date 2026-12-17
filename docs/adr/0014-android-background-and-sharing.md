# 0014. Android: always-on foreground service, share sheet through the UI, MediaStore move

- **Status:** Accepted
- **Date:** 2026-12-17
- **Deciders:** Claude (the owner asked not to wait on decisions)

## Context

Phase 3 acceptance needs transfers both ways with the app in the background,
and sending from the Android share sheet. Android stops background apps' network
work within minutes unless a foreground service runs, and Wi-Fi drops
multicast and goes to power save without locks. Shared files and picked files
arrive as `content://` URIs, which the core can't read.

## Decision

- **Foreground service, started with the app.** `ZenfyService` starts when the
  UI loads and runs until the user taps **Quit** on its notification, like the
  desktop tray. It holds a `MulticastLock` and a low-latency `WifiLock`.
  The type is `connectedDevice` (talking to devices on the local network),
  which has no daily time limit, unlike `dataSync` on Android 15. The
  notification is silent and minimal. It is not sticky: if the process dies,
  the node is gone, so the service is not restarted alone.
- **One inline plugin, no separate crate.** `ZenfyPlugin.kt` lives in the app
  module and is registered from Rust with `register_android_plugin`. Commands:
  `takeShared`, `importUris`, `publish`.
- **Share sheet through the UI.** The activity accepts `SEND` and
  `SEND_MULTIPLE` for any type. The plugin keeps the last share. The UI asks
  for it on start and whenever it becomes visible, copies files into the cache,
  and asks the user to tap a nearby device. Text shares send as text.
- **Received files move to `Downloads/Zenfy`** through MediaStore when each item
  completes (Android 10+), keeping their folders. On Android 8 and 9 they stay
  in app storage, because shared storage there needs a runtime storage
  permission. Copies in the cache are cleared on the next start.
- **UI on mobile** hides the folder picker, the save-folder setting and
  "Show in folder" (files have moved, and Android has no reveal-in-folder).

## Alternatives considered

- **Start the service only while a transfer runs.** Receiving needs the node
  reachable before a transfer starts, so the app would still need to be open.
- **`dataSync` service type.** Limited to 6 hours a day on Android 15.
- **Plugin events for shares.** Needs ACL permissions for an inline plugin;
  polling on visibility is simpler and costs nothing while idle.
- **Ask for storage permission on Android 8–9.** Adds a prompt for a shrinking
  share of devices; can be revisited if users ask.

## Consequences

- A permanent (minimal) notification while Zenfy runs. Android 13+ asks for
  notification permission on first start; the service runs even if denied.
- History entries on Android point at the old app-storage path after the move;
  "Show in folder" is hidden for that reason. A later change can record the
  MediaStore URI.
- Not yet run on a device: the emulator test only checks start-up.
