//! QUIC endpoint, sessions, and the send/receive engine with resume.
//!
//! **Status (Phase 0):** placeholder crate. Implementation lands in Phase 1.

#![forbid(unsafe_code)]

/// Crate version, for diagnostics.
pub const VERSION: &str = env!("CARGO_PKG_VERSION");

#[cfg(test)]
mod tests {
    #[test]
    fn version_is_set() {
        assert!(!super::VERSION.is_empty());
    }
}
