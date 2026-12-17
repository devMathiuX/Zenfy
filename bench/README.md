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
| 1 × 40 MiB | 0.10–0.13 s | — | Baseline for the next row |
| 10,000 × 4 KB (40 MiB) | 0.42–0.44 s (≈ 3.5–4 × the baseline; was 2.2–2.8 s) | ≤ 2 × | **Over budget** |
| Peer discovery (mDNS and beacon, same host) | < 1 s | ≤ 2 s | Same host only |
| Memory during transfer | Bounded by design: ≤ 4 × 1 MiB chunks per stream per side | Constant | Not measured with a profiler yet |

### Why many small files are slow, and what to try

Every file costs one QUIC stream, one `ItemDone`/`ItemAck` round trip, a
blocking-pool task on each side, `open`/`rename` and, before ADR 0009, an
`fsync`. Done so far:

1. Read buffers sized to the file (the sender used to allocate 1 MiB per
   read): 2.4 s → 1.6 s.
2. No per-file `fsync` under 1 MiB (ADR 0009): 1.6 s → 0.95 s.
3. Batch streams: up to 256 small files on one stream (ADR 0010):
   0.95 s → 0.43 s.

Still to try: acknowledge items in batches, and measure on a real disk and
LAN, where the per-file `create`/`rename` cost may differ a lot from this VM.

## Desktop app (Phase 2a)

2026-12-17, same VM. Linux build, run under Xvfb with software rendering
(no GPU) and `WEBKIT_DISABLE_COMPOSITING_MODE=1`. Real desktops will differ;
Windows (WebView2) and macOS (WKWebView) are not measured yet.

| Metric | Result | Budget | Status |
|---|---|---|---|
| `.deb` installer | 3.1 MiB | ≤ 10 MB | Met |
| AppImage | 78 MiB | ≤ 10 MB | **Over.** It bundles WebKitGTK; every Tauri AppImage does. Prefer `.deb`/`.rpm` |
| Launch to window shown | 511 ms | ≤ 500 ms | Just over, measured under Xvfb |
| Idle memory, private (app + 2 WebKit processes) | ≈ 70 MiB | ≤ 60 MB | **Over** |
| Idle memory, PSS (counts shared libraries) | ≈ 220 MiB | — | With compositing on: ≈ 315 MiB |
| Idle CPU | 0 % | ≈ 0 % | Met (`top` over 3 s) |

How it was measured: `xdotool search --sync --name Zenfy` for the window,
`/proc/<pid>/smaps_rollup` (`Pss`, `Private_Dirty`) for memory.
