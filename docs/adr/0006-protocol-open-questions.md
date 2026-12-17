# 0006. Resolve the protocol draft's open questions

- **Status:** Accepted
- **Date:** 2026-12-17
- **Deciders:** founding engineer (owner delegated: "don't wait for my decisions")

## Context

`docs/PROTOCOL.md` draft 1 left four questions open (§11). The owner asked the
team to proceed with the recommended options and record them.

## Decision

1. **One-off transfers from unverified peers are allowed.** The accept dialog
   labels the sender "Unverified device", shows its avatar and device ID, and
   offers *Accept*, *Decline* and *Verify & trust*. Unverified peers can never
   be auto-accepted. A *known* device ID with a changed fingerprint is still
   blocked until re-verified (it is not treated as merely "unverified").
2. **QR-initiated contact may skip the code comparison.** Scanning the QR code
   is an authentic channel that pins the fingerprint; a mismatch aborts.
3. **Default parallel data streams: 8**, tunable 1–64. To be revisited with
   Phase 1 benchmark numbers (10k small files test).
4. **Ports:** QUIC `52790/udp` (ephemeral fallback), beacon `52791/udp`.

## Alternatives considered

- **Always pair before any transfer:** safer against confused users, but adds
  a step to every first send and contradicts "tap, send, done". The encryption
  is the same either way; pairing only adds identity assurance, which matters
  most for trust and auto-accept.
- **16 default streams:** more parallelism for tiny files, more memory per
  session on phones. Measure first.

## Consequences

PROTOCOL.md §6.3 and §11 are updated. The UI must clearly distinguish
verified, unverified and "identity changed" senders. SECURITY.md T2 residual
risk now includes users accepting files from unverified devices (contents are
still encrypted in transit; the risk is who sent them).
