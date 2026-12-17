//! Zenfy Wire Protocol: message types, framing and versioning.
//!
//! This crate is pure: it performs no I/O and does not depend on an async runtime.
//! The normative specification lives in `docs/PROTOCOL.md`; constants here must
//! match it.

#![forbid(unsafe_code)]

use core::net::{Ipv4Addr, Ipv6Addr};

mod frame;
mod ids;
mod message;
pub mod path;
mod stream;
mod uri;

pub use frame::{FRAME_HEADER_LEN, FrameError, decode_body, encode, frame_len};
pub use ids::{DeviceId, DeviceType, Fingerprint, IdParseError};
pub use message::*;
pub use stream::{BATCH_MAX_FILE, BATCH_STREAM_ID, STREAM_HEADER_LEN, StreamHeader};
pub use uri::{PairingUri, UriError};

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

/// Maximum number of items in one `Offer`.
pub const MAX_ITEMS_PER_OFFER: usize = 10_000;

/// Maximum length in bytes of a relative path in an `Offer`.
pub const MAX_PATH_LEN: usize = 4096;

/// Maximum length in bytes of one path component after sanitization.
pub const MAX_COMPONENT_LEN: usize = 255;

/// Maximum length in bytes of a device name.
pub const MAX_DEVICE_NAME_LEN: usize = 64;

/// Maximum number of extensions on one message.
pub const MAX_EXTENSIONS: usize = 64;

/// Maximum number of capabilities in a `Hello`.
pub const MAX_CAPS: usize = 64;

// Compile-time invariants on the constants above.
const _: () = {
    assert!(BEACON_GROUP_V4.is_multicast());
    assert!(BEACON_GROUP_V6.is_multicast());
    // Both ports sit in the IANA dynamic range, which IANA never assigns.
    assert!(DEFAULT_QUIC_PORT >= 49152 && BEACON_PORT >= 49152);
    assert!(DEFAULT_QUIC_PORT != BEACON_PORT);
    assert!(MAX_INLINE_TEXT_LEN < MAX_CONTROL_FRAME_LEN as usize);
};

/// Returns whether a peer speaking `version` can talk to this build.
///
/// Peers are compatible when their major versions match.
#[must_use]
pub fn is_compatible(version: (u16, u16, u16)) -> bool {
    version.0 == PROTOCOL_VERSION.0
}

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

    #[test]
    fn compatibility_follows_major_version() {
        assert!(is_compatible((1, 9, 3)));
        assert!(!is_compatible((2, 0, 0)));
        assert!(!is_compatible((0, 1, 0)));
    }
}
