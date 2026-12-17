# 0003. Wrap postcard messages in a self-describing envelope

- **Status:** Accepted (2026-12-17, owner delegated the decision)
- **Date:** 2026-12-17
- **Deciders:** founding engineer (owner delegated)

## Context

The spec asks for `postcard`-encoded control messages, and for a rule that
unknown message types or fields are ignored when flagged optional and rejected
otherwise. `postcard` is not self-describing: a decoder cannot skip a field or
a message it does not know, and adding a field to a struct breaks older
decoders.

## Decision

Every control frame is an **envelope** whose header is fixed and versioned,
with a postcard body:

```
u32  length     (big-endian, of everything after this field; ≤ MAX_CONTROL_FRAME_LEN)
u16  msg_type   (big-endian)
u8   flags      (bit 0 = OPTIONAL; others reserved, must be 0)
...  body       (postcard)
```

- An unknown `msg_type` with `OPTIONAL` set is skipped (the length tells how
  far). Without `OPTIONAL` it is a protocol error.
- Structs never change shape within a major version. New data goes in a
  trailing `extensions: Vec<Extension>` field present on every message from
  v1.0, where `Extension = { id: u16, optional: bool, data: Vec<u8> }`. Unknown
  optional extensions are ignored; unknown required extensions are an error.

## Alternatives considered

- **Protobuf / CBOR:** self-describing, but heavier dependencies and slower
  than postcard for our hot paths; the spec names postcard.
- **Version-gated structs only:** forces a major bump for every new field.

## Consequences

Decoders are simple and fuzzable (fixed 7-byte header, then bounded body).
Three bytes of overhead per frame beyond a plain length prefix, irrelevant on the control stream.
`zenfy-proto` owns the envelope and its proptest/fuzz targets.
