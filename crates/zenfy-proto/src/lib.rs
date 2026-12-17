//! Zenfy Wire Protocol: message types, framing and versioning.
//!
//! This crate is pure: it performs no I/O and does not depend on an async runtime.
//! The normative specification lives in `docs/PROTOCOL.md`.
//!
//! **Status (Phase 0):** only the protocol constants exist. Message types and
//! framing land in Phase 1.

#![forbid(unsafe_code)]

use core::net::{Ipv4Addr, Ipv6Addr};

/// Protocol version spoken by this build, as `(major, minor, patch)`.
pub const PROTOCOL_VERSION: (u16, u16, u16) = (1, 0, 0);

/// TLS ALPN identifier negotiated on every QUIC connection.
pub const ALPN: &[u8] = b"zenfy/1";

/// DNS-SD service type used for mDNS discovery.
pub const MDNS_SERVICE_TYPE: &str = "_zenfy._udp.local.";

/// Default UDP port for the QUIC endpoint. Falls back to an ephemeral port if busy.
pub const DEFAULT_QUIC_PORT: u16 = 52790;

/// UDP port of the multicast beacon fallback.
pub const BEACON_PORT: u16 = 52791;

/// IPv4 multicast group of the beacon (organization-local scope, RFC 2365).
pub const BEACON_GROUP_V4: Ipv4Addr = Ipv4Addr::new(239, 255, 77, 90);

/// IPv6 multicast group of the beacon (site-local scope, `ff05::/16`).
pub const BEACON_GROUP_V6: Ipv6Addr = Ipv6Addr::new(0xff05, 0, 0, 0, 0, 0, 0x7a65, 0x6e66);

/// Largest control frame body accepted, in bytes. Any larger length prefix is a
/// protocol error and closes the connection.
pub const MAX_CONTROL_FRAME_LEN: u32 = 1024 * 1024;

/// Text and clipboard payloads up to this size travel inline in an `Offer`.
pub const MAX_INLINE_TEXT_LEN: usize = 64 * 1024;

// Compile-time invariants on the constants above.
const _: () = {
    assert!(BEACON_GROUP_V4.is_multicast());
    assert!(BEACON_GROUP_V6.is_multicast());
    // Both ports sit in the IANA dynamic range, which IANA never assigns.
    assert!(DEFAULT_QUIC_PORT >= 49152 && BEACON_PORT >= 49152);
    assert!(DEFAULT_QUIC_PORT != BEACON_PORT);
    assert!(MAX_INLINE_TEXT_LEN < MAX_CONTROL_FRAME_LEN as usize);
};

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn service_type_is_fully_qualified() {
        assert!(MDNS_SERVICE_TYPE.starts_with("_zenfy._udp"));
        assert!(MDNS_SERVICE_TYPE.ends_with(".local."));
    }

    #[test]
    fn alpn_carries_major_version() {
        let expected = format!("zenfy/{}", PROTOCOL_VERSION.0);
        assert_eq!(ALPN, expected.as_bytes());
    }
}
