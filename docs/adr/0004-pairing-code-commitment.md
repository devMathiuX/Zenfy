# 0004. Derive the pairing code with a commit-then-reveal exchange

- **Status:** Accepted (2026-12-17, owner delegated the decision)
- **Date:** 2026-12-17
- **Deciders:** founding engineer (owner delegated)

## Context

On first contact both screens show a 6-digit verification code. If the code
is a pure function of the two certificate fingerprints, an active attacker in
the middle (Mallory) talks to Alice with key M1 and to Bob with key M2. Alice
sees `code(A, M1)` and Bob sees `code(M2, B)`. Mallory can generate keypairs
offline until the two codes match. With 10^6 possible codes this takes about a
million key generations: seconds on a laptop. The check would give almost no
protection.

## Decision

The code binds both fingerprints **and** two fresh random nonces, exchanged
with a commitment so neither side can choose its nonce after seeing the other's.
This is the pattern of Bluetooth LE Secure Connections "numeric comparison"
and of ZRTP's SAS.

Inside the established TLS session (each side already knows the other's
certificate fingerprint `fA`, `fB`):

1. The initiator (A) picks a 32-byte random `nA` and sends
   `PairCommit { c = BLAKE3-derive-key("zenfy-pair-commit-v1", fA ‖ fB ‖ nA) }`.
2. The responder (B) picks `nB` and sends `PairNonce { nB }`.
3. A sends `PairReveal { nA }`. B checks the commitment; mismatch aborts.
4. Both compute
   `h = BLAKE3-derive-key("zenfy-pair-code-v1", fA ‖ fB ‖ nA ‖ nB)` and show
   `code = u32_be(h[0..4]) mod 10^6`, zero-padded to 6 digits. An optional
   emoji sequence uses further bytes of `h`.

Mallory must commit to `nA'` toward Bob before learning Alice's values, so she
gets exactly **one** guess per attempt: success probability 10^-6, and a
failed attempt is visible to both users as a mismatching code.

## Alternatives considered

- **Fingerprint-only code (original spec):** vulnerable to offline grinding as
  described above.
- **Longer code (e.g. 12 digits):** raises grinding cost but hurts usability
  and is still offline-attackable.
- **SPAKE2 / PAKE with a typed code:** stronger, but requires typing a code on
  one device; the spec asks for compare-and-confirm.

## Consequences

Pairing adds one round trip (three small messages) on first contact only.
`zenfy-crypto` implements the derivation as pure functions with test vectors in
`docs/PROTOCOL.md`. Trusted peers skip pairing and rely on fingerprint pinning.
