# Changelog

All notable changes to Zenfy. The format follows
[Keep a Changelog](https://keepachangelog.com/en/1.1.0/), and versions follow
[Semantic Versioning](https://semver.org/).

## [Unreleased]

### Added
- Zenfy protocol draft 3: QUIC with TLS 1.3, Ed25519 device identity,
  commit-then-reveal pairing codes, resume, batch streams for small files.
- Core crates and the `zenfy` command-line tool: discovery (mDNS and beacon),
  send and receive files, folders and text, trusted devices, loopback bench.
- Desktop app (Windows, macOS, Linux): nearby devices, drag and drop, history,
  settings, tray, light and dark themes, English and Spanish.
- Android app: background receiving, Share → Zenfy, saves to Downloads/Zenfy.
- iOS app (simulator-tested): saves to Files → On My iPhone → Zenfy.
- Release workflow, download page and signed in-app updates (ADR 0017).
- Unsigned iOS IPA in CI for sideloading.

### Fixed
- iPhones now show up on other devices: iOS announces Zenfy through Bonjour,
  because sideloaded builds can't send multicast themselves (ADR 0018).
- iPhones are seen by Android and Windows even where their mDNS record isn't:
  devices answer each other's beacons directly, so an iPhone that can't send
  multicast still shows up, and sending to a PC no longer hangs (ADR 0019).
- iPhone: the app follows the phone's language (Spanish was ignored), and the
  top device is no longer cut off under the tabs.
- New devices show up without restarting Zenfy: while the app is on screen it
  asks the network again every 2 seconds for the first 20 seconds after it
  opens or comes back to the front, then every 10 seconds.

### Known gaps
- Mobile apps only lightly tested on real devices.
- iOS has no signed build; sideload the CI IPA (docs/RELEASING.md).
