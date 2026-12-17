# Zenfy architecture

- **Status:** Phase 0 (skeleton). Crates exist as compiling stubs.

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
- Event-driven only: no polling loops or timers while idle.

## Crate status

| Crate | Phase 0 | Phase 1 target |
|---|---|---|
| zenfy-proto | protocol constants + compile-time checks | envelope, messages, proptest, fuzz targets |
| zenfy-crypto | stub | identity, certs, fingerprints, pairing code + vectors |
| zenfy-discovery | stub | mDNS, beacon, manual/QR parsing |
| zenfy-transfer | stub | QUIC endpoint, engine, resume |
| zenfy-core | protocol version helper | Node API + event stream |
| zenfy-cli | prints version | send / receive / peers / trust / bench |

## Decisions

See [`adr/`](adr/).
