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
| Idle memory, Zenfy process only, private | ≈ 25–37 MiB | ≤ 60 MB (ADR 0012) | Met |
| Idle memory, private (app + 2 WebKit processes) | ≈ 70 MiB | reported, not budgeted | — |
| Idle memory, PSS (counts shared libraries) | ≈ 220 MiB | — | With compositing on: ≈ 315 MiB |
| Idle CPU | 0 % | ≈ 0 % | Met (`top` over 3 s) |

How it was measured: `xdotool search --sync --name Zenfy` for the window,
`/proc/<pid>/smaps_rollup` (`Pss`, `Private_Dirty`) for memory.

### All three desktops (Phase 2c, CI runners)

From the **App bundles** workflow (GitHub-hosted runners, 2026-12-17). These
are shared VMs without a GPU, so treat the numbers as rough. Real laptops
should do better on startup and similar on memory.

| Metric | Linux (ubuntu-22.04) | Windows (windows-latest) | macOS (macos-15, universal) | Budget |
|---|---|---|---|---|
| Installer | `.deb` 3.2 MiB, `.rpm` 3.2 MiB, AppImage 78 MiB | NSIS `.exe` 2.0 MiB, `.msi` 2.7 MiB | `.dmg` 5.2 MiB | ≤ 10 MB |
| Launch to window | 511 ms (Xvfb, local VM) | 97 ms (window handle; the page paints later) | 2,680 ms (includes `open` and AppleScript polling) | ≤ 500 ms |
| Idle memory | ≈ 70 MiB private | 97–101 MiB private (app + 6 WebView2 processes), 308 MiB working set | 136 MiB RSS (app + WebKit) | ≤ 60 MB |
| Idle CPU | 0 % | 0.3 % | 0.1 % | ≈ 0 % |

**Memory is over budget on every OS.** Most of it is the system webview
(WebKitGTK, WebView2, WKWebView), which Zenfy doesn't control; the app
process itself is about 25–37 MiB private on Linux. Reaching 60 MB with the
webview included would need a non-webview UI, which the spec rules out
(Tauri). [ADR 0012](../docs/adr/0012-desktop-memory-budget-excludes-webview.md)
applies the 60 MB budget to the Zenfy process alone and reports the webview
next to it. Linux meets it; the scripts now print the app-only number on
Windows and macOS too. The startup probes on Windows and macOS measure different things and
need a better method (time to first paint, reported by the page itself).
