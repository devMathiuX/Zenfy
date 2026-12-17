//! Public facade of Zenfy. The app and the CLI talk only to this crate.
//!
//! Start a [`Node`], read [`Event`]s from the returned channel, and answer
//! prompts with [`Node::accept`], [`Node::decline`] and
//! [`Node::confirm_pairing`].

#![forbid(unsafe_code)]

pub mod names;
mod node;
pub mod store;

pub use node::{Config, Event, FailureKind, Node, NodeError, SessionId, Target};
pub use zenfy_crypto::PairingCode;
pub use zenfy_discovery::{DiscoveredPeer, Source};
pub use zenfy_proto::{
    DEFAULT_QUIC_PORT, DeviceId, DeviceType, Fingerprint, PairingUri, cancel_reason,
};
pub use zenfy_transfer::{
    IncomingItem, PeerInfo, Role, SendItem, SendSource, SessionOutcome, Tuning, collect_items,
    text_item,
};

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
