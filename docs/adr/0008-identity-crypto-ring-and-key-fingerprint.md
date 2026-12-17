# 0008. Use `ring` for Ed25519 and fingerprint the raw public key

- **Status:** Accepted
- **Date:** 2026-12-17
- **Deciders:** founding engineer (owner delegated)

## Context

The spec lists `ed25519-dalek` for identity keys and `rcgen` for certificates,
and PROTOCOL draft 1 defined the fingerprint as `BLAKE3(SubjectPublicKeyInfo)`.
`rustls`, `quinn` and `rcgen` already need a crypto provider; we use `ring`.

## Decision

1. **Ed25519 via `ring`**, not `ed25519-dalek`. `ring` is already in the
   dependency tree for TLS; it generates, signs and verifies Ed25519 and emits
   the PKCS#8 document that `rcgen` and `rustls` consume directly. One crypto
   library instead of two.
2. **Fingerprint = `BLAKE3(raw 32-byte Ed25519 public key)`**, so the device ID
   (`BLAKE3(public_key)[0..16]`, as in the spec) is simply the fingerprint's
   first 16 bytes.
3. **Binding the certificate to the key without a full X.509 parser.** Our
   rustls verifiers accept only the `ED25519` signature scheme (TLS 1.3 only),
   extract the Ed25519 SPKI from the peer certificate by its fixed RFC 8410
   DER prefix (requiring exactly one occurrence), and verify the handshake
   signature **with that extracted key**. The fingerprint is computed from the
   same extracted key. A certificate that embeds someone else's key cannot
   complete the handshake, because the attacker cannot sign with it.

## Alternatives considered

- **`ed25519-dalek` + `ring`:** two implementations of the same primitive.
- **`x509-parser` for SPKI extraction:** a correct general parser, but adds a
  dependency tree (nom, der-parser, …) for one field; the signature binding
  above makes a minimal extraction safe.
- **Fingerprint the whole certificate:** would change whenever the certificate
  is regenerated.

## Consequences

PROTOCOL.md §2.3 is updated. rustls 0.23.49 deprecates the `ring` provider
because it lacks post-quantum key exchange (X25519MLKEM768). A LAN attacker who
records traffic today and gets a quantum computer later could decrypt it. We
accept this for Phase 1 and will evaluate `aws-lc-rs` (post-quantum hybrid, but
a heavier build for Android, iOS and Windows) before v1.0. Certificates must be Ed25519. Test vectors for the
pairing code are cross-checked against the Python `blake3` package.
