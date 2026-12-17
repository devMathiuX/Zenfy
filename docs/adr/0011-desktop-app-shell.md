# 0011. Desktop app: separate Cargo workspace and a thin event bridge

- **Status:** Accepted
- **Date:** 2026-12-17
- **Deciders:** Claude (owner's standing rule: take the recommended option, record it here)

## Context

Phase 2 adds the Tauri 2 desktop app. Tauri needs webview system libraries
(WebKitGTK on Linux), a built front-end and much longer compile times. The
core crates, the CLI and their CI jobs need none of that. The spec also says
the Tauri layer must stay thin, with no business logic in TypeScript.

## Decision

- `app/src-tauri` is **its own Cargo workspace** (excluded from the root
  one), with its own `Cargo.lock` and CI job. It depends on `zenfy-core` by
  path.
- The shell exposes one command per `Node` call (`send_paths`, `send_text`,
  `accept`, `decline`, `confirm_pairing`, `cancel`, plus `self_info` and
  `peers`). Every command that touches the node is `async`, so it runs on
  the Tokio runtime the node spawns its tasks on.
- Core events are converted to camelCase JSON on one channel,
  `zenfy://event`. Progress is coalesced per session to one message every
  100 ms at most, with a deadline set when the first update arrives, so a
  steady stream of events can't delay it forever. No timer runs while idle.
- The UI is Svelte 5 with runes, hand-written CSS with the brand tokens,
  and no UI kit. Transfer bookkeeping is a pure reducer with unit tests.
- Tauri crates resolve to 2.11 (the newest that fits MSRV 1.88). The npm
  packages are pinned to the same minor versions, because the Tauri CLI
  refuses to build when they differ.

## Alternatives considered

- **App crate inside the root workspace.** Every `cargo test --workspace`
  and the MSRV job would need WebKitGTK and the built UI. Rejected.
- **One Tauri event per core event.** Simple, but 10,000 small files would
  mean tens of thousands of IPC messages. Rejected for coalescing.
- **State in Rust, UI only renders snapshots.** More IPC and more code for
  the same result at this size. May revisit if the UI grows.

## Consequences

- Two lock files to keep updated. cargo-deny currently checks only the root
  workspace; the app's dependencies need the same check (follow-up).
- The app is tested in three layers: Rust unit tests for the event mapping,
  Vitest for the reducer, i18n and formatting, and a manual run under Xvfb
  (both directions with the CLI). There are no automated end-to-end UI
  tests yet.
