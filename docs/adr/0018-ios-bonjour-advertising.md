# 0018. iOS announces itself through Bonjour

- **Status:** Accepted
- **Date:** 2026-12-18
- **Deciders:** Claude (the owner asked not to wait on decisions)

## Context

ADR 0015 left iPhone discovery open until a device test. The owner sideloaded
the unsigned IPA (no `com.apple.developer.networking.multicast` entitlement)
and found that the iPhone lists Android and Windows devices, and transfers
work, but Android and Windows never list the iPhone.

Since iOS 14, an app's own sockets can't send multicast without that
entitlement. Zenfy's discovery (`mdns-sd` and the UDP beacon) uses its own
sockets, so the iPhone hears other devices' announcements but its own never
leave the phone. Registering a service through Apple's Bonjour APIs goes
through the system mDNS responder instead, and needs only
`NSBonjourServices` (`_zenfy._udp`, already declared) and the local network
permission.

## Decision

- A small Tauri plugin, `tauri-plugin-zenfy-ios` (`app/src-tauri/plugins/ios`,
  Swift package in `swift/`), publishes the `_zenfy._udp` service with
  `NetService`. Instance name, port and TXT keys are the ones `mdns-sd` uses
  everywhere else (`Node::mdns_txt`), so Android, Windows, macOS and Linux
  see an ordinary Zenfy peer. No protocol change.
- The app publishes after the node starts and again after a rename.
- The plugin withdraws the service when the app goes to the background and
  publishes it again when the app returns: a suspended app can't answer
  QUIC, and the mDNS responder would otherwise keep announcing it.
- `mdns-sd` and the beacon keep running on iOS; browsing through them works,
  as the device test showed. Their failed sends are harmless.
- The plugin crate is the only Zenfy crate without `unsafe_code = "forbid"`:
  `tauri::ios_plugin_binding!` declares the Swift entry point as an
  `unsafe extern` function. There is no other unsafe code in it.

## Alternatives considered

- **Request the multicast entitlement.** Needs a paid Apple developer account
  and Apple's approval, and doesn't help sideloaded builds signed with a free
  Apple ID.
- **Unicast "I'm here" packets from the iPhone to peers it found.** No native
  code, but Windows' firewall drops unsolicited inbound UDP (ADR 0016), and
  peers that the iPhone can't hear would still miss it.
- **`NWListener` with a Bonjour service.** Wants to own the listening port,
  which `quinn` already owns. `NetService` can advertise a port it doesn't
  own. It is marked deprecated but still works and is still in the SDK.
- **Browsing through `NWBrowser` too.** Not needed now; revisit if a future
  iOS stops delivering multicast to `mdns-sd`.

## Consequences

- iPhones are visible to other devices while Zenfy is open on screen.
- The iOS build compiles a Swift package; it only builds on macOS (CI).
- There is no Mac in the development environment, so this was checked by CI
  builds and the owner's device test, not locally.
