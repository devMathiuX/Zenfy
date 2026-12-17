# 0010. Send small files in batches on one stream

- **Status:** Accepted
- **Date:** 2026-12-17
- **Deciders:** Claude (owner's standing rule: take the recommended option, record it here)

## Context

After ADR 0009, 10,000 × 4 KB still took about 0.95 s on loopback, about
7 × the time of one 40 MiB file (budget: 2 ×). More parallel streams did
not help. The remaining cost per file was one QUIC stream plus one
blocking-pool task on each side, and one channel for each.

## Decision

We will add capability `Batch` (code 4) and a batch stream (PROTOCOL.md
§7.1). The stream header's `item_id` is the reserved value `0xFFFFFFFF` and
its `offset` field holds the record count. Each record reuses the 12-byte
stream header layout as `(item_id, len)` and is followed by the file's
bytes. Files of at most 256 KiB that start at offset 0 go in batches of up
to 256 files or 8 MiB. Each batch takes one blocking task per side.
`ItemDone` and `ItemAck` stay per file, so progress, hash checks and failures
work as before.

The receiver now accepts data streams until `SessionDone`, because it can
no longer count them in advance.

## Alternatives considered

- **Tar-like archive of the whole selection.** Fewer bytes of framing, but
  it loses per-file progress, per-file failure and resume, and needs its
  own parser on the receiver.
- **Batch `ItemDone`/`ItemAck` too.** A few % more, at the cost of a new
  message type. The control messages are not the bottleneck now. Not ruled
  out later.
- **Larger blocking pool or more streams.** Measured: no gain past 8
  streams.

## Consequences

- 10,000 × 4 KB: about 0.95 s → 0.43 s on loopback (about 3.5–4 × one big
  file). Still over the 2 × budget. What remains is mostly `create`,
  `write` and `rename` for 10,000 files on ext4, plus hashing.
- A batch record is at most 256 KiB, read fully into memory. With 16 records
  queued per stream and 8 streams, the worst case is about 32 MiB on the
  receiver.
- Peers without `Batch` get one stream per file, as before.
- Item id `0xFFFFFFFF` is now reserved and `Offer` validation rejects it.
