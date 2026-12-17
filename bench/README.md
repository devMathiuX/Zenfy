# Benchmarks

**Status (Phase 0):** placeholder. No numbers exist yet.

Phase 1 adds:

- `criterion` benches for hot paths (framing, hashing, path sanitization).
- `zenfy bench --to <PEER> --size 5G` for end-to-end throughput, compared to an
  `iperf3` baseline on the same link.
- Scripts reproducing every budget in the master spec §3: throughput, 10,000 ×
  4 KB files, constant memory during transfer, discovery time.

Every phase summary reports the measured numbers and the hardware they came from.
