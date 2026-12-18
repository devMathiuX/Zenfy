<div align="center">

# zenfy

**Send files. Stay zen.**

Open-source file transfer between nearby devices on the same network.
No account, no cloud, no internet.

</div>

> **Status: Phase 4 (iOS), pre-release.** The command-line tool, the desktop
> app and the Android app build and run; the iOS app runs in the simulator.
> Mobile apps are not yet tested on real devices, and there is no signed
> release yet. See the roadmap below.

## What it will do

Open Zenfy on two devices on the same Wi-Fi. They see each other. Tap, send,
done, as fast as the network allows. Files, folders, text and clipboard, on
Android, iOS, Windows, macOS and Linux.

- **Private:** everything stays on your local network, end-to-end encrypted
  (QUIC + TLS 1.3, pinned device keys). No telemetry.
- **Fast:** parallel streams, built to saturate the link.
- **Light:** small Rust core, Tauri 2 shell.
- **Open:** documented protocol ([docs/PROTOCOL.md](docs/PROTOCOL.md)) that
  anyone can implement.

## Repository layout

```
crates/   Rust workspace: proto, crypto, discovery, transfer, core, cli
docs/     PROTOCOL, ARCHITECTURE, SECURITY (threat model), ADRs
brand/    logo concepts and guidelines
bench/    benchmark notes and results
fuzz/     cargo-fuzz targets (nightly)
```

## Build

Requires Rust (the repo pins 1.100.0; MSRV 1.88).

```sh
cargo build --release -p zenfy-cli
cargo test --workspace
```

### Desktop app

The app lives in `app/` (Svelte 5 UI) and `app/src-tauri/` (Tauri 2 shell).
It is its own Cargo workspace, so the core crates build without webview
libraries. On Linux, install `libwebkit2gtk-4.1-dev`,
`libayatana-appindicator3-dev`, `librsvg2-dev` and `libxdo-dev` first.

```sh
cd app
npm ci
npm run tauri dev            # run with hot reload
npm run tauri build          # installers in src-tauri/target/release/bundle
npm run check && npm test    # UI typecheck and unit tests
```

### Android app

The same app builds for Android (min SDK 26). You need the Android SDK, NDK
29 and the Rust Android targets (`rustup target add aarch64-linux-android
armv7-linux-androideabi x86_64-linux-android i686-linux-android`).

```sh
cd app
export ANDROID_HOME=~/Android/Sdk NDK_HOME=$ANDROID_HOME/ndk/29.0.14206865
npx tauri android dev                          # run on a device or emulator
npx tauri android build --apk --split-per-abi  # unsigned APKs, one per ABI
```

Received files land in `Downloads/Zenfy` (Android 10+). Zenfy keeps
receiving in the background while its notification shows; tap **Quit** there
to stop it. Share files or text from any app with **Share → Zenfy**.
Android support has not been tested on real devices yet.

### iOS app

The iOS build needs a Mac with Xcode. CI builds it for the simulator on every
change (`.github/workflows/ios.yml`).

```sh
cd app
rustup target add aarch64-apple-ios aarch64-apple-ios-sim
npx tauri ios dev       # simulator or a connected iPhone
```

Zenfy on iOS receives only while it is open, and saves to **Files → On My
iPhone → Zenfy**. Finding devices on a real iPhone is untested (see ADR 0015).

## Command line

```sh
zenfy receive                      # wait for transfers, save to ~/Downloads/Zenfy
zenfy send photo.jpg               # send to the only device nearby
zenfy send ./album --to "Still River"
zenfy send --text "hola" --to 192.168.1.20:52790
echo "from stdin" | zenfy send - --to zenfy://192.168.1.20:52790/<id>/<fingerprint>
zenfy peers                        # devices nearby
zenfy id                           # this device's ID and QR pairing URI
zenfy trust list | remove <ID> | auto-accept <ID> on
zenfy bench --size 2G              # loopback benchmark
```

On first contact both devices show the same 6-digit code and emoji; confirm
they match and the devices trust each other from then on. Allow UDP port 52790
(QUIC) and 52791 (discovery beacon) through your firewall, plus mDNS (5353).

## Roadmap

| Phase | Scope | Status |
|---|---|---|
| 0 | Workspace, CI, protocol and security drafts, logo concepts | done |
| 1 | Core crates and CLI: discovery, transfer, resume, integrity | done (LAN throughput test pending) |
| 2 | Desktop app (Windows, macOS, Linux) | done (idle memory: ADR 0012) |
| 3 | Android | done (real-device test pending) |
| 4 | iOS (sideloaded IPA) | in progress |
| 5 | Brand polish, release pipeline, v1.0 | planned |

Downloads: https://devmathiux.github.io/Zenfy/ (always the newest release).
Installed apps offer updates in a pop-up. Maintainers: see
[docs/RELEASING.md](docs/RELEASING.md).

## Security

See [SECURITY.md](SECURITY.md) to report a vulnerability, and
[docs/SECURITY.md](docs/SECURITY.md) for the threat model.

## License

Licensed under either of [Apache License, Version 2.0](LICENSE-APACHE) or
[MIT license](LICENSE-MIT) at your option. Unless you explicitly state
otherwise, any contribution you submit is dual licensed as above, without any
additional terms or conditions.
