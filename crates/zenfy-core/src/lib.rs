//! Public facade of Zenfy. The app and the CLI talk only to this crate.
//!
//! **Status (Phase 0):** placeholder. `Node`, the event stream, settings and
//! history land in Phase 1.

#![forbid(unsafe_code)]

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
