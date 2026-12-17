# 0005. On resume, the receiver re-hashes the partial file

- **Status:** Accepted (2026-12-17, owner delegated the decision)
- **Date:** 2026-12-17
- **Deciders:** founding engineer (owner delegated)

## Context

Integrity uses a streaming BLAKE3 hash. Resume continues a `*.zenfy-part`
file from an offset. The `blake3::Hasher` state cannot be serialized, so the
hash of the already-received prefix is lost when the process stops.

## Decision

On resume, the receiver re-reads the partial file from disk, rebuilding the
hasher state, before it sends `Answer.resume = (item_id, offset)`. The sender
sends the full-file hash in `ItemDone` as usual, and the receiver compares.

The sidecar records only the last offset that was fully written and
`fsync`ed (written at checkpoints, e.g. every 64 MiB and on clean shutdown),
plus the item's size and mtime from the offer. Any mismatch in size or mtime
discards the partial file and restarts from zero.

## Alternatives considered

- **BLAKE3 verified streaming (bao):** per-chunk verification and resumable
  state, but adds a dependency and outboard tree storage; reconsider if
  rehash time becomes a problem.
- **Sender rehashes the prefix and sends its hash:** double the reads, and
  still cannot detect which byte went wrong.

## Consequences

Resuming a very large file costs one local sequential read of the prefix
(roughly 1–3 s per GB on SSD; much more on slow phone storage). This is
measured in Phase 1 and the decision revisited if it hurts.
