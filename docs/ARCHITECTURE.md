# Zenfy architecture

- **Status:** Phase 1. Core crates and CLI implemented and tested on loopback.

## Layers

```
┌──────────────────────────────┐   ┌───────────────────┐
│ app/ (Tauri 2 + Svelte 5)    │   │ zenfy-cli         │
│  thin: commands ↔ events     │   │  `zenfy` binary   │
└──────────────┬───────────────┘   └─────────┬─────────┘
               │      only public API        │
               ▼                             ▼
        ┌──────────────────────────────────────────┐
        │ zenfy-core: Node, events, settings,      │
        │ trust store, history                     │
        └───────┬──────────────────┬───────────────┘
                ▼                  ▼
     ┌──────────────────┐  ┌──────────────────────┐
     │ zenfy-discovery  │  │ zenfy-transfer       │
     │ mDNS, beacon,    │  │ QUIC endpoint,       │
     │ manual, QR       │  │ sessions, engine     │
     └────────┬─────────┘  └──────────┬───────────┘
              ▼                       ▼
     ┌──────────────────────────────────────────┐
     │ zenfy-proto (wire types, framing)        │   pure, no I/O,
     │ zenfy-crypto (identity, certs, pairing)  │   no Tokio
     └──────────────────────────────────────────┘
```

Platform code (Android Kotlin, iOS Swift) lives in Tauri plugins and reaches
the core only through Rust traits: `PlatformDiscovery`, `PlatformStorage`,
`PlatformKeepAlive`. The core stays portable and testable on desktop CI.

## Rules

- `zenfy-proto` and `zenfy-crypto` do no I/O and do not depend on Tokio.
- The app and CLI depend only on `zenfy-core`.
- No business logic in TypeScript.
- `#![forbid(unsafe_code)]` everywhere unless an ADR grants an exception.
- Event-driven only: no polling loops or timers w## Crate status

| Crate | What it does |
|---|---|
| zenfy-proto | Envelope framing, all v1 messages and limits, path sanitization, QR URI, stream header |
| zenfy-crypto | Ed25519 identity (`ring`), self-signed certs, fingerprints, commit-then-reveal pairing code |
| zenfy-discovery | mDNS (`mdns-sd`), signed multicast beacon, TXT parsing |
| zenfy-transfer | QUIC endpoint with pinning verifiers, sender/receiver engines, resume |
| zenfy-core | `Node`: identity and trust store on disk, discovery, accept loop, events, decisions |
| zenfy-cli | `zenfy send/receive/peers/id/trust/bench` |

## Data path

```
sender                                         receiver
spawn_blocking: read 1 MiB, hash  ─┐           ┌─ quinn read_chunk
   bounded channel (4 chunks)      │  QUIC uni │   bounded channel (4 chunks)
quinn write_chunk (zero copy) ─────┘  stream   └─ spawn_blocking: write, hash,
                                                  checkpoint sidecar every 64 MiB
```

Up to 8 data streams run at once (`parallel`). The control stream has one
writer task and one reader task, so control reads are never cancelled
mid-frame inside `select!`.

 / bench |

## Desktop app

```
Svelte UI (app/src)          Tauri shell (app/src-tauri)         zenfy-core
  invoke("send_paths") ───▶  command ─────────────────────────▶  Node::send
  listen("zenfy://event") ◀─ pump: Event → UiEvent (JSON) ◀────  event channel
```

- The shell is thin: each command calls one `Node` method, and the pump
  turns core events into camelCase JSON (`app/src-tauri/src/events.rs`).
- Progress is coalesced to at most one message per session every 100 ms,
  so many small files don't flood the webview. No timer runs while idle.
- UI state is a pure reducer (`app/src/lib/transfers.ts`) plus Svelte 5
  runes; all text comes from `app/src/lib/i18n.ts` (English and Spanish).
- Settings that the core needs (device name, save folder, auto-accept) live
  in `settings.json` and are changed through `Node` setters, which apply them
  at once (a rename re-announces the device). UI-only preferences (theme,
  language) live in the webview's `localStorage`.
- The core writes `history.json` when a session ends: newest first, at most
  200 entries and 50 item names each. Sent entries keep the picked paths for
  "Send again".
- Closing the window hides it to the tray; receiving stays on.
- See ADR 0011.

## Android

- Same Rust shell and Svelte UI; `cfg(desktop)` gates the tray and
  close-to-tray. The Gradle project in `app/src-tauri/gen/android` is
  committed, with Kotlin in `app/src/main/java/app/zenfy/`.
- `ZenfyService` (foreground, type `connectedDevice`) starts with the app and
  keeps it reachable in the background until **Quit** in its notification. It
  holds a Wi-Fi `MulticastLock` (mDNS and the beacon see nobody without it)
  and a low-latency `WifiLock`.
- `ZenfyPlugin.kt` is the Rust ↔ Kotlin bridge (`app/src-tauri/src/android.rs`):
  `importUris` copies picker URIs to files, `takeShared` hands the UI the last
  share-sheet payload, `publish` moves each received file to
  `Downloads/Zenfy` through MediaStore. See ADRs 0013 and 0014.

## iOS

- Same shell and UI. The Xcode project (`app/src-tauri/gen/apple`) is
  committed; extra Info.plist keys are in `app/src-tauri/Info.ios.plist`.
- Received files go to Documents (visible in the Files app). Foreground only.
- Discovery on devices may need the multicast entitlement or a Bonjour path.
  See ADR 0015.

## Decisions

See [`adr/`](adr/).
