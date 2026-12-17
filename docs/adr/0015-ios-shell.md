# 0015. iOS: same Tauri app, Documents folder, foreground only, Bonjour risk

- **Status:** Accepted
- **Date:** 2026-12-17
- **Deciders:** Claude (the owner asked not to wait on decisions)

## Context

Phase 4 brings Zenfy to iOS as a sideloaded IPA. There is no Mac in the
development environment, so the Xcode project is generated and built on
GitHub's macOS runners. iOS differs from Android in three ways that matter:

1. Apps can't run in the background indefinitely; there is no equivalent of
   a foreground service for a LAN server.
2. Since iOS 14, an app that sends or receives multicast with its own sockets
   needs the `com.apple.developer.networking.multicast` entitlement, which
   Apple grants on request. mDNS through Apple's Bonjour APIs only needs the
   local network prompt and `NSBonjourServices`. Zenfy's discovery
   (`mdns-sd` and the UDP beacon) uses its own sockets.
3. Files apps see an app's Documents folder only when the app opts in.

## Decision

- Same Rust shell and Svelte UI, `cfg(target_os = "ios")` where it differs.
  The Xcode project (`app/src-tauri/gen/apple`) is committed; extra Info.plist
  keys live in `app/src-tauri/Info.ios.plist`, which the Tauri CLI merges.
- Received files go to the app's Documents folder, shown in **Files → On My
  iPhone → Zenfy** (`UIFileSharingEnabled`, `LSSupportsOpeningDocumentsInPlace`).
- Zenfy receives while it is open. No background receiving in this phase.
- We declare `NSLocalNetworkUsageDescription` and `NSBonjourServices`
  (`_zenfy._udp`) now, and test discovery on a device before deciding between
  (a) requesting the multicast entitlement and (b) adding a Bonjour
  (`NWBrowser`/`NWListener`) discovery path for iOS. Sending by address or QR
  code works without either.
- CI builds for the simulator without signing and runs a smoke test. Signed
  device builds come in Phase 5 through CI secrets; no certificate or
  provisioning profile is stored in the repository.

## Alternatives considered

- **Request the multicast entitlement first.** Takes an Apple developer
  account and review; can't be tested before a device run shows it's needed.
- **Background tasks (`BGProcessingTask`).** The system decides when they run;
  they can't keep a server reachable.
- **Share extension now.** A separate target with its own process; deferred
  until the main app works on a device.

## Consequences

- iPhones are reachable only while Zenfy is on screen.
- Discovery may not work on a real iPhone until (a) or (b) above lands. The
  simulator uses the Mac's network stack, so it can't show this.
- The local network prompt text is English only for now (needs
  `InfoPlist.strings` per language).
