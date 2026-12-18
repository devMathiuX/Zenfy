//! Public facade of Zenfy. The app and the CLI talk only to this crate.
//!
//! Start a [`Node`], read [`Event`]s from the returned channel, and answer
//! prompts with [`Node::accept`], [`Node::decline`] and
//! [`Node::confirm_pairing`].

#![forbid(unsafe_code)]

pub mod history;
pub mod names;
mod node;
mod peers;
pub mod store;

pub use node::{Config, Event, FailureKind, Node, NodeError, SessionId, Target};
pub use zenfy_crypto::PairingCode;
pub use zenfy_discovery::{DiscoveredPeer, Source};
pub use zenfy_proto::{
    DEFAULT_QUIC_PORT, DeviceId, DeviceType, Fingerprint, ItemKind, PairingUri, cancel_reason,
};
pub use zenfy_transfer::{
    IncomingItem, PeerInfo, Role, SendItem, SendSource, SessionOutcome, Tuning, collect_items,
    text_item,
};

/// This device's LAN addresses, as the OS would pick them to reach the
/// network. No packet is sent: connecting a UDP socket only selects a route.
#[must_use]
pub fn local_ips() -> Vec<std::net::IpAddr> {
    let probe = |bind: &str, to: &str| -> Option<std::net::IpAddr> {
        let s = std::net::UdpSocket::bind(bind).ok()?;
        s.connect(to).ok()?;
        let ip = s.local_addr().ok()?.ip();
        (!ip.is_unspecified() && !ip.is_loopback()).then_some(ip)
    };
    // Documentation addresses (RFC 5737 / RFC 3849): routable lookups, never contacted.
    [
        probe("0.0.0.0:0", "192.0.2.1:9"),
        probe("[::]:0", "[2001:db8::1]:9"),
    ]
    .into_iter()
    .flatten()
    .collect()
}

/// Crate version, for diagnostics.
pub const VERSION: &str = env!("CARGO_PKG_VERSION");

/// Protocol version spoken by this build, formatted as semver.
#[must_use]
pub fn protocol_version() -> String {
    let (major, minor, patch) = zenfy_proto::PROTOCOL_VERSION;
    format!("{major}.{minor}.{patch}")
}

#[cfg(test)]
mod tests {
    #[test]
    fn protocol_version_is_semver() {
        assert_eq!(super::protocol_version().split('.').count(), 3);
    }
}
