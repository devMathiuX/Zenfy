# Benchmarks

`zenfy bench` starts two nodes in one process and sends over loopback. It
measures Zenfy's own cost (hashing, disk, QUIC, encryption) with no real
network. **It is not the LAN throughput test**: the ≥ 90 % of iperf3 budget
needs two machines and is not measured yet.

```sh
cargo build --release -p zenfy-cli
target/release/zenfy bench --size 2G               # one large file
target/release/zenfy bench --size 40M --files 10000 # 10,000 × 4 KB
target/release/zenfy bench --size 2G --bbr          # BBR instead of CUBIC
```

## Results

Phase 1, 2026-12-17. Cloud VM, 4 vCPU, ext4 on virtio disk, Rust 1.100,
release build. Sender, receiver and disk share the same 4 cores.

| Test | Result | Budget | Status |
|---|---|---|---|
| 1 × 2 GiB, CUBIC | 492–508 MiB/s (4.1–4.3 Gbit/s) | ≥ 90 % of link | Loopback only; fast enough for gigabit and Wi-Fi 6. LAN not measured |
| 1 × 2 GiB, BBR | 440 MiB/s (3.7 Gbit/s) | — | Slower here, so CUBIC stays the default |
| 1 × 40 MiB | 0.13 s | — | Baseline for the next row |
| 10,000 × 4 KB (40 MiB) | 2.2–2.8 s (≈ 17–21 × the baseline) | ≤ 2 × | **Over budget** |
| Peer discovery (mDNS and beacon, same host) | < 1 s | ≤ 2 s | Same host only |
| Memory during transfer | Bounded by design: ≤ 4 × 1 MiB chunks per stream per side | Constant | Not measured with a profiler yet |

### Why many small files are slow, and what to try

Every file costs one QUIC stream, one `ItemDone`/`ItemAck` round trip, a
blocking-pool task on each side, `open`/`rename` and an `fsync`. Measured:
skipping `fsync` saves ≈ 0.7 s of the 2.6 s. Candidates for Phase 2:

1. Pack many small files into one data stream (a framed sequence of items),
   so the per-file cost is a few bytes, not a stream and a task.
2. Group durability: one `fsync` per batch of small files instead of per file
   (needs an ADR, because the spec says "fsync at item completion").
3. Acknowledge items in batches.
