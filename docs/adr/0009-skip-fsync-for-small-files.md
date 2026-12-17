# 0009. Skip the per-file fsync for files under 1 MiB

- **Status:** Accepted
- **Date:** 2026-12-17
- **Deciders:** Claude (owner's standing rule: take the recommended option, record it here)

## Context

The spec budget for 10,000 × 4 KB files is at most 2 × the time of one file
of the same total size. Phase 1 measured 17–21 ×. Profiling with
`zenfy bench --size 40M --files 10000` (4 vCPU, ext4) found two causes:

1. The sender allocated a 1 MiB read buffer for every read, even for a 4 KB
   file. Fixed by sizing the buffer to what is left: 2.4 s → 1.6 s. No ADR
   needed for that.
2. One `fsync` per file. ext4 serializes fsyncs through its journal, so more
   parallel streams don't help (8, 32 and 64 streams all took about 1.55 s).
   Skipping it: 1.6 s → 0.95 s.

The spec says "fsync at item completion", so changing it needs a record.

## Decision

We will `fsync` a received file before the rename only when it is 1 MiB or
larger. Smaller files are written, hashed, checked against `ItemDone` and
renamed, and the OS writes them out on its normal schedule (seconds on
Linux, macOS and Windows). Resume checkpoints (ADR 0005) still `fsync`.

## Alternatives considered

- **Keep fsync for every file.** Safest, but costs about 75 µs per file
  here, more than the copy itself, and much more on slow disks.
- **One fsync per batch of files.** Same durability gap between batches,
  more code, and std has no portable `syncfs`.
- **fsync on a background pool after the ack.** Same gap, plus a queue
  that can grow without bound.
- **Pack small files into one stream.** Still worth doing (it removes the
  per-file stream and task cost), but it does not remove the fsync cost.
  Tracked separately.

## Consequences

- 10,000 × 4 KB: 2.2–2.8 s → about 0.95 s. Still over the 2 × budget
  (about 7 ×). The remaining cost is per-file streams, tasks, `open` and
  `rename`; packing is the next step.
- Risk: after a power cut within a few seconds of a transfer, a small file
  the receiver acknowledged may be empty or missing. The sender never
  deletes its originals, so the user can resend. This is the same
  guarantee as `cp`, `rsync` and most file transfer apps.
- Large files keep the old guarantee, at a cost that is small next to the
  transfer time.
