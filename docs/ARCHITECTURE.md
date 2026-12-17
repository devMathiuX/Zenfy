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

## Decisions

See [`adr/`](adr/).
