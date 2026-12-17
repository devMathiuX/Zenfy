//! Device identity (Ed25519), self-signed certificates, fingerprints and pairing codes. Pure: no I/O, no async runtime.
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
