# Zenfy threat model

- **Status:** Draft for owner review (Phase 0)
- **Last updated:** 2026-12-17

This document describes what Zenfy protects, from whom, and how. To report a
vulnerability, see [`/SECURITY.md`](../SECURITY.md).

## 1. Assets

1. **File contents** in transit (confidentiality and integrity).
2. **Device identity keys** (an attacker with a key can impersonate a trusted device).
3. **The trust store** (which devices are trusted and auto-accepted).
4. **The receiving device's filesystem** (must not be written outside the
   chosen folder, filled up, or overwritten).
5. **Metadata:** device names, file names, sizes and who sends to whom.

## 2. Trust boundaries and assumptions

- The local network is **hostile**. Anyone on the same Wi-Fi can sniff, inject,
  spoof mDNS and beacons, and attempt man-in-the-middle attacks.
- The user's device and OS are trusted. Malware with the user's privileges is
  out of scope (it could read files directly).
- Users verify the 6-digit code honestly when they choose to pair.
- Zenfy makes **no** network connections outside the LAN, except the opt-in
  update check against GitHub Releases over HTTPS.

## 3. Threats and mitigations

| # | Threat | Mitigation | Residual risk |
|---|---|---|---|
| T1 | **Passive sniffing** on the LAN | Mandatory TLS 1.3 over QUIC; no plaintext mode exists | Traffic analysis: sizes and timing are visible |
| T2 | **Active MITM / impersonation** at first contact | Mutual certificates, fingerprint pinning, 6-digit code with commit-then-reveal (ADR 0004) so the attacker gets one 10⁻⁶ guess | Users who skip verification, tap "confirm" without comparing, or accept a one-off transfer from an unverified device (ADR 0006) |
| T3 | **Impersonating a trusted device** later | The device ID is derived from the public key and checked against the certificate, so no one can present a trusted device ID with another key. A changed fingerprint for a known ID (only possible with a corrupted trust store) still blocks the session until codes are compared again | An attacker can reuse a trusted device's *name* with a new key; it shows up as a new, unverified device. The UI must make that visible (Phase 2: warn when an unverified device uses a trusted device's name) |
| T4 | **Spoofed discovery** (fake mDNS / beacons, name squatting) | Discovery is only a hint; identity is proven in TLS. Beacons are signed and bound to the device ID. UI shows avatar derived from device ID, not just the name | A new device can pick a misleading name; avatar and verification code help |
| T5 | **Malicious sender: path traversal** | Strict receiver-side sanitization (PROTOCOL §8), no-follow opens, final containment check; proptest + fuzzing | Platform filesystem quirks; covered by tests per OS |
| T6 | **Malicious sender: disk exhaustion / spam** | Explicit accept by default; disk-space check with reserve; items-per-offer cap; offer rate limit; one pending offer per peer | A trusted auto-accept peer can still fill space up to the reserve |
| T7 | **Malicious packets** (parser bugs, memory blow-up) | Length caps on every field checked before allocation; `forbid(unsafe_code)`; `cargo-fuzz` targets for framing and discovery parsers run in CI | Bugs in dependencies (quinn, rustls, mdns-sd); tracked by cargo-audit |
| T8 | **Corrupted or tampered data** | BLAKE3 over every file on both sides; QUIC/TLS integrity on every packet | None known |
| T9 | **Identity key theft** from disk | OS keystore where available; otherwise `0600` app-private file | Root/admin malware; unencrypted backups on some platforms |
| T10 | **Downgrade** to weaker crypto or an older protocol | TLS 1.3 only, fixed ALPN `zenfy/1`, major-version check after Hello | — |
| T11 | **Denial of service** on the LAN (connection floods) | Connection and handshake rate limits per source IP; idle timeouts; no work before the TLS handshake completes | A determined LAN attacker can always jam Wi-Fi |
| T12 | **Malicious update** | Opt-in only; Tauri updater manifests and release artifacts are minisign-signed; SHA256SUMS published | Compromise of the release signing key |
| T14 | **Recorded traffic decrypted later** (quantum) | — | The `ring` TLS provider has no post-quantum key exchange (ADR 0008); revisit before v1.0 |
| T13 | **Privacy leak via network calls** | No telemetry or analytics; the only outbound call is the opt-in update check | GitHub sees the IP of users who opt in |

## 4. Security-relevant defaults

- Receive mode is on while the app is open, but **every** offer needs explicit
  acceptance unless the sender is trusted **and** auto-accept was turned on for it.
- Auto-accept is off by default, per device.
- Discovery stops when the app is backgrounded (mobile) or minimized to tray
  with "visible to others" turned off (desktop, Phase 2 setting).

## 5. Verification plan

- Unit and property tests: framing, path sanitization, resume, pairing code.
- Fuzz targets (Phase 1): envelope decoder, every message body, beacon parser,
  TXT record parser, QR URI parser. CI runs each ≥ 10 min without crashes.
- Integration tests: fingerprint change blocks transfer; hash mismatch deletes
  the partial file; traversal attempts never write outside the target folder.
- `cargo-deny` and `cargo-audit` on every PR.

## 6. Open questions

- Should device names be hidden from discovery until the app is in the
  foreground on desktop too?
