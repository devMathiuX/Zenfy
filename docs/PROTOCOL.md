# Zenfy Wire Protocol v1

- **Status:** Draft for owner review (Phase 0). Not yet implemented.
- **Version:** 1.0.0-draft.3
- **Last updated:** 2026-12-17

This document specifies how two Zenfy devices on the same local network find
each other, authenticate, and transfer files, folders and text. It is meant to
be complete enough for an independent implementation. The key words MUST,
SHOULD and MAY are used as in RFC 2119.

Constants referenced here are defined in `crates/zenfy-proto/src/lib.rs` and
MUST stay in sync with this document.

---

## 1. Overview

```
Discovery (mDNS / beacon / manual / QR)
        │  learns: address, port, device ID, (fingerprint for QR)
        ▼
QUIC + TLS 1.3 connection, ALPN "zenfy/1", mutual self-signed certificates
        │  each side learns the other's certificate fingerprint
        ▼
Control stream (bidirectional, stream 0 opened by the initiator)
        │  Hello ⇄ Hello  →  [Pairing on first contact]  →  Offer → Answer
        ▼
Data streams (unidirectional, sender → receiver, one per item, bounded pool)
        │  ItemDone / ItemAck on the control stream
        ▼
SessionDone, then connection close
```

All integers on the wire outside postcard bodies are **big-endian**.

---

## 2. Identity

### 2.1 Identity key

- Each device generates an **Ed25519** keypair on first launch.
- Storage: the OS keychain/keystore where available (Keychain, Android
  Keystore-wrapped file, Windows DPAPI/Credential Manager, Secret Service);
  otherwise an app-private file with `0600` permissions.

### 2.2 Device ID

```
device_id = BLAKE3(ed25519_public_key)[0..16]      (16 bytes)
```

Displayed as RFC 4648 base32, lowercase, no padding (26 characters), and MAY be
grouped in blocks of 4 for display. Example: `k3vq 7x2m …`.

### 2.3 Certificate and fingerprint

- Each device builds a **self-signed X.509 v3 certificate** with `rcgen`, signed
  by the identity key (Ed25519 signature algorithm), with:
  - Subject CN = base32 device ID
  - SAN dNSName = `<device_id>.zenfy.invalid`
  - Validity: from 2000-01-01 to 9999-12-31 (expiry is not used for trust)
- **Fingerprint** = `BLAKE3(ed25519_public_key)` (32 bytes, ADR 0008). The
  device ID is therefore the fingerprint's first 16 bytes. Regenerating the
  certificate does not change the fingerprint.
- The public key is read from the certificate's single Ed25519
  SubjectPublicKeyInfo (RFC 8410 DER prefix `30 2a 30 05 06 03 2b 65 70 03 21 00`).
  The TLS verifier checks the handshake signature with that same key, so the
  fingerprint always belongs to the key that signed.
- Implementations MUST verify that `Hello.id` equals the first 16 bytes of the
  peer's fingerprint. A mismatch is a fatal error.

---

## 3. Discovery

A device announces itself while the app is open and its receive mode is on.
Discovery only yields **hints**: address, port and claimed identity.
Authentication always happens in the TLS handshake and `Hello` exchange.

### 3.1 mDNS / DNS-SD (primary)

- Service type: `_zenfy._udp.local.`
- Instance name: the device name (DNS-SD escaping applies); on conflict, the
  standard ` (2)` suffix.
- SRV port: the QUIC port.
- TXT records (all keys lowercase, values UTF-8):

| Key | Value | Example |
|---|---|---|
| `v` | protocol major version | `1` |
| `id` | base32 device ID | `k3vq7x2m…` |
| `n` | device name (≤ 64 bytes) | `Quiet Maple` |
| `t` | device type code | `d` |
| `p` | QUIC port (redundant with SRV; for broken resolvers) | `52790` |

Receivers MUST ignore unknown TXT keys and records with `v` ≠ their major
version (they MAY show the device as "needs update").

**iOS:** publishes the service through Bonjour (the system mDNS responder),
with `NSBonjourServices = ["_zenfy._udp"]` and `NSLocalNetworkUsageDescription`,
because an app's own multicast sockets can't send without Apple's multicast
entitlement (ADR 0018). The record is identical to the one above, and it is
withdrawn while the app is in the background. **Android:** holds a `WifiManager.MulticastLock` only while
discovery is active.

### 3.2 Multicast beacon (fallback)

Covers networks where mDNS is filtered, and devices that can't send multicast
(iOS without Apple's multicast entitlement, ADR 0019): those still receive
beacons and answer them by unicast.

- IPv4 group `239.255.77.90` (organization-local scope, RFC 2365), IPv6 group
  `ff05::7a65:6e66`, UDP port `52791`. Both ports are in the IANA dynamic range
  (49152–65535), which IANA does not assign.
- TTL / hop limit 1.
- Schedule: announce at start and after 1, 3, 7, 15 and 31 s, then stop. A
  device replies with one announce to a beacon from another device ID
  (rate-limited to one per peer per 5 s), so devices that arrive later are
  still found. The reply goes to the group and also by unicast to the
  sender's address and port, so a device that can't send multicast is still
  seen, and a stateful firewall admits the reply as an answer to the sender's
  own multicast. No timer runs once the schedule ends. A goodbye is sent on
  stop.
- Refresh: while its device list is on screen, a device MAY announce again
  (the reference app does every 2 s for 20 s after it comes to the front,
  then every 10 s). A device found by beacon that hasn't been heard for 30 s
  while refreshing is dropped: devices that can't send multicast can't send a
  goodbye either.
- Implementations MAY run the beacon alongside mDNS (the reference
  implementation does, because the cost is a few packets per minute at most).

Packet layout (max 512 bytes):

```
magic      4  bytes  "ZNFY"
version    1  byte   protocol major (1)
kind       1  byte   0 = announce, 1 = goodbye
body_len   2  bytes  length of body
body       n  bytes  postcard: Beacon { id: [u8;16], name: String, dtype: DeviceType,
                                         port: u16, pubkey: [u8;32], ts: u64 }
signature  64 bytes  Ed25519 over magic..body with the identity key
```

Receivers MUST check `BLAKE3(pubkey)[0..16] == id`, verify the signature, drop
packets whose `ts` (Unix seconds) is more than 120 s from local time, and drop
oversize packets before parsing. The signature prevents casual spoofing of
names; it does not replace TLS authentication.

### 3.3 Manual and QR

- **Manual:** the user enters `IP:port` (IPv4 or bracketed IPv6). The identity is
  learned during the handshake and goes through pairing like any new peer.
- **QR:** encodes
  `zenfy://<host>:<port>/<device_id_base32>/<fingerprint_base32>`.
  Scanning pins the fingerprint up front. If the handshake presents a
  different fingerprint the connection MUST be aborted. Because the QR channel
  is authentic (the user physically scanned it), a QR-initiated first contact
  MAY skip the code comparison.

---

## 4. Transport

- QUIC v1 (RFC 9000) via `quinn`, TLS 1.3 via `rustls`.
- ALPN: `zenfy/1`. Connections with any other ALPN are refused.
- **Mutual TLS**: both sides present their self-signed certificate. Certificate
  verification is replaced by **fingerprint pinning**: the verifier accepts any
  well-formed certificate, records its fingerprint, and the application layer
  decides trust (§6). Signature verification of the handshake itself is
  performed normally, proving possession of the private key.
- Default port `52790/udp`; if busy, an ephemeral port is used and announced.
- Idle timeout 30 s; keep-alive 10 s only while a session is active.
- Recommended transport tuning (informative): stream receive window ≥ 16 MiB,
  connection window ≥ 64 MiB, BBR congestion control where available, GSO/GRO
  enabled, socket buffers ≥ 4 MiB.

---

## 5. Control stream

### 5.1 Framing (envelope)

See ADR 0003. Every control message is one frame:

```
u32  length     length of everything after this field, ≤ 1 MiB (MAX_CONTROL_FRAME_LEN)
u16  msg_type
u8   flags      bit 0 = OPTIONAL; bits 1–7 reserved, MUST be 0 on send,
                and a frame with a reserved bit set MUST be rejected
...  body       postcard encoding of the message struct
```

- A `length` over the cap, or a body that fails to decode, is a protocol error:
  send `Cancel { reason: Protocol }` if possible and close the connection.
- Unknown `msg_type`: skip if `OPTIONAL`, otherwise protocol error.
- Every message struct ends with `extensions: Vec<Extension>`,
  `Extension { id: u16, optional: bool, data: Vec<u8> }`. Unknown optional
  extensions are ignored; an unknown required extension is a protocol error.
- Collections have caps: ≤ 10,000 items per offer, ≤ 4,096 bytes per path,
  ≤ 64 extensions per message.

### 5.2 Messages

| Type | Name | Direction | Body (before `extensions`) |
|---|---|---|---|
| 0x0001 | `Hello` | both | `version: (u16,u16,u16), id: [u8;16], name: String, dtype: DeviceType, caps: Vec<u16>, pair_required: bool` |
| 0x0010 | `PairCommit` | initiator → | `c: [u8;32]` |
| 0x0011 | `PairNonce` | ← responder | `n: [u8;32]` |
| 0x0012 | `PairReveal` | initiator → | `n: [u8;32]` |
| 0x0013 | `PairResult` | both | `confirmed: bool` |
| 0x0020 | `Offer` | sender → | `session_id: [u8;16], items: Vec<OfferItem>` |
| 0x0021 | `Answer` | ← receiver | `session_id, accepted: Vec<u32>, resume: Vec<(u32, u64)>` |
| 0x0030 | `ItemDone` | sender → | `item_id: u32, blake3: [u8;32]` |
| 0x0031 | `ItemAck` | ← receiver | `item_id: u32, ok: bool, error: Option<u16>` |
| 0x0040 | `SessionDone` | sender → | `` |
| 0x00F0 | `Cancel` | both | `reason: CancelReason, item_id: Option<u32>` |

```
OfferItem {
  id: u32,                 // unique within the session
  rel_path: String,        // '/'-separated, relative; sanitized by the receiver
  size: u64,
  mtime: Option<u64>,      // Unix seconds
  mime: Option<String>,
  kind: ItemKind,          // File | Dir | Text
  text: Option<String>,    // inline payload when kind = Text and ≤ 64 KiB
}

caps: u16 codes   Resume=1 Zstd=2 Clipboard=3 Batch=4; unknown codes are ignored
CancelReason (u16): User=1 Declined=2 Timeout=3 DiskFull=4 Protocol=5
  Integrity=6 FingerprintChanged=7 TooLarge=8 RateLimited=9 Io=10 PairingFailed=11
ItemAck.error uses the same codes. DeviceType (u8): Unknown=0 Phone=1 Tablet=2
  Desktop=3 Laptop=4.
```

### 5.3 Session flow

```
Sender (initiator)                         Receiver
  │── Hello ──────────────────────────────▶│
  │◀─────────────────────────────── Hello ──│   versions checked (§5.4)
  │   [first contact: pairing, §6.2]        │
  │── Offer {session_id, items[]} ────────▶│   user sees accept dialog
  │◀──── Answer {accepted[], resume[]} ────│
  │══ data streams (≤ N concurrent) ══════▶│
  │── ItemDone {item_id, blake3} ─────────▶│   compares with streaming hash
  │◀────────────── ItemAck {item_id, ok} ──│
  │── SessionDone ────────────────────────▶│
  │        either side: Cancel{reason} at any time
```

- `Answer` with an empty `accepted` list means declined.
- `Cancel { reason }` MAY also be signalled by closing the QUIC connection with
  the reason code as the application error code. Implementations MUST treat
  both forms the same. The reference implementation closes the connection,
  because a cancelled task may not be able to write to the control stream.
- Closing: the receiver closes the connection (code 0) after reading
  `SessionDone`; the sender closes it after reading a declining `Answer`.
- The receiver MUST reply to an `Offer` within 120 s (the user may be slow) or
  the sender gives up with `Cancel { Timeout }`.
- Directories (`kind = Dir`) create empty folders; files imply their parents.
- Text items with inline `text` need no data stream and no `ItemDone`; once
  accepted, the receiver sends `ItemAck` for them right after `Answer`.

### 5.4 Versioning

`Hello.version` is semver. Peers with different **major** versions MUST close
with `Cancel { Protocol }` after `Hello`; the UI shows "needs update". Minor
and patch differences are compatible; new features are gated by `caps`, which
each side intersects.

---

## 6. Pairing and trust

### 6.1 Trust store

Each device keeps a map `device_id → { fingerprint, name, trusted_at,
auto_accept: bool }`. `auto_accept` defaults to `false`.

- **Known and fingerprint matches:** no pairing step.
- **Unknown device ID:** first-contact pairing (§6.2).
- **Known device ID, different fingerprint:** the session is blocked. Both UIs
  show a warning ("This device's identity changed"). The transfer proceeds only
  if the user explicitly re-confirms, which runs pairing again.

### 6.2 When pairing runs

After the `Hello` exchange the initiator (sender) decides:

- It runs pairing if the receiver's `Hello.pair_required` is `true`, or if the
  initiator itself wants to verify the receiver (first contact by default).
- Otherwise it sends `Offer` directly; the receiver then shows the sender as
  verified (trusted, matching fingerprint) or "Unverified device" (§6.4).

The receiver sets `pair_required` when the sender's device ID is known with a
different fingerprint, and MAY set it by policy for unknown devices. If it set
`pair_required` and receives anything other than `PairCommit`, it closes with
`Cancel { FingerprintChanged }` or `Cancel { PairingFailed }`.

### 6.3 First-contact verification code (commit-then-reveal)

See ADR 0004. After `Hello`, with `fA` = initiator fingerprint and
`fB` = responder fingerprint (32 bytes each):

1. A → `PairCommit { c = BLAKE3-derive-key("zenfy-pair-commit-v1", fA ‖ fB ‖ nA) }`
2. B → `PairNonce { nB }`
3. A → `PairReveal { nA }`; B verifies `c`, aborting on mismatch.
4. Both compute `h = BLAKE3-derive-key("zenfy-pair-code-v1", fA ‖ fB ‖ nA ‖ nB)`
   and display `code = u32_be(h[0..4]) mod 1_000_000`, zero-padded to 6 digits.
   Optionally, an emoji sequence from `u32_be(h[4..8])`: bits 0–5, 6–11,
   12–17 and 18–23 index the 64-entry table in `zenfy-crypto/src/pairing.rs`.
5. Each user confirms the codes match; each side sends `PairResult`. Both must
   be `true` for the peer to become trusted.

`nA`, `nB` are 32 bytes from a CSPRNG and MUST NOT be reused.

Test vector (cross-checked with the Python `blake3` package):

```
fA = 11 × 32 bytes, fB = 22 × 32 bytes, nA = aa × 32 bytes, nB = bb × 32 bytes
commitment = be387ae4b95e2f099e82a8547cf5bdd8559d02b9edfdca88af5cded6e8b4ed0a
code       = 314674
```

### 6.4 Receiving without pairing

A receiver MAY accept a one-off transfer from an untrusted peer without
pairing (the accept dialog then shows "Unverified device"). This keeps the
"tap, send, done" flow for casual use; pairing is required for trust and
auto-accept. *(Open question for owner review: keep this, or always pair?)*

---

## 7. Data streams

- Opened by the sender as **unidirectional** QUIC streams, one per accepted
  file item, at most `N` concurrently (default 8, tunable 1–64). Many small
  files are pipelined: a new stream opens as soon as one finishes, never one
  round trip per file.
- Stream header:

```
u32  item_id
u64  offset      // 0, or the resume offset from Answer
```

  followed by raw bytes until the stream's FIN. The number of bytes MUST equal
  `size − offset`.
- The receiver writes to `<name>.zenfy-part`, hashing as it writes. It renames
  to the final name only after a matching `ItemDone` hash. Files of 1 MiB or
  more are also `fsync`ed first (ADR 0009).
- Optional `zstd` (only when both have `Cap::Zstd` and the MIME type is clearly
  compressible) wraps the byte stream; negotiated per item via an `OfferItem`
  extension. Off by default.

### 7.1 Batch streams

When both peers list `Cap::Batch`, the sender MAY put several small files on
one stream instead of one stream each (ADR 0010). This removes the per-stream
and per-task cost that dominates transfers of many small files.

```
u32  item_id = 0xFFFFFFFF   // BATCH_STREAM_ID; no offer item may use it
u64  count                  // number of records, 1 ..= accepted file items
count × {
  u32  item_id
  u64  len                  // MUST equal the item's size; ≤ 262,144 bytes
  len bytes
}
```

- Only files of at most 256 KiB that start at offset 0 (no resume) go in a
  batch. The sender keeps a batch to at most 256 files or 8 MiB and sends
  `ItemDone` for each file right after its record.
- The receiver rejects a record for an unknown or already-claimed item, a
  record whose `len` differs from the offered size, or one over 256 KiB, as
  a protocol error. Each file is then handled as in §7 (hash check, rename,
  `ItemAck`).
- With batching, the receiver cannot know how many data streams to expect,
  so it accepts streams until `SessionDone`.

---

## 8. Receiver-side path handling

Every `rel_path` from the network is untrusted. The receiver MUST:

1. Split on `/` only. Reject empty paths and paths over 4,096 bytes.
2. Reject any component that is empty, `.`, `..`, or contains `\`, `:`, NUL or
   any control character (U+0000–U+001F, U+007F).
3. Reject absolute paths and Windows drive or UNC prefixes.
4. Replace characters invalid on the local filesystem (`<>:"|?*` on Windows)
   with `_`; strip trailing dots and spaces from components.
5. Rename Windows reserved names (`CON`, `PRN`, `AUX`, `NUL`, `COM1`–`COM9`,
   `LPT1`–`LPT9`, with or without extension) by appending `_`.
6. Truncate each component to 255 bytes (on a UTF-8 boundary, keeping the
   extension).
7. Resolve collisions with existing files by suffixing ` (1)`, ` (2)` … before
   the extension.
8. After joining with the destination directory, verify the result is still
   inside it (no symlink escape: open with no-follow where supported).

---

## 9. Integrity and resume

- **Integrity:** both sides compute BLAKE3 over the file contents while
  streaming. On `ItemDone`, a mismatch fails the item
  (`ItemAck { ok: false, error: Integrity }`) and the partial file is deleted.
- **Resume** (requires `Cap::Resume` on both): the receiver keeps
  `<name>.zenfy-part` plus a sidecar `<name>.zenfy-part.meta` holding
  `{ session_offer_hash, size, mtime, verified_offset }`. On a new `Offer` for
  the same item (same relative path, size and mtime from the same device ID),
  it re-hashes the partial file up to `verified_offset` (ADR 0005) and sends
  `Answer.resume = (item_id, verified_offset)`.
- Partial files older than 7 days are deleted on startup.

---

## 10. Limits and abuse resistance

| Limit | Default |
|---|---|
| Control frame body | 1 MiB |
| Items per offer | 10,000 |
| Pending offers per peer | 1 |
| Offers per peer per minute | 10 (then `Cancel { RateLimited }`) |
| Total offer size | must fit in free disk space minus 1 GiB reserve |
| Path length / component | 4,096 / 255 bytes |
| Beacon packet | 512 bytes |

---

## 11. Resolved questions

Resolved in ADR 0006: unverified one-off transfers allowed (§6.4); QR contact
may skip the code comparison (§3.3); default 8 parallel streams; ports 52790 and
52791.

## 12. Changelog

- **1.0.0-draft.3** (2026-12-17): batch streams (§7.1, ADR 0010); no fsync
  for files under 1 MiB (ADR 0009).
- **1.0.0-draft.2** (2026-12-17): open questions resolved (ADR 0006).
- **1.0.0-draft.1** (2026-12-17): first draft.
