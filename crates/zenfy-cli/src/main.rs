//! `zenfy` command-line tool.
//!
//! **Status (Phase 0):** prints version information only. Commands
//! (`send`, `receive`, `peers`, `trust`, `bench`) land in Phase 1.

#![forbid(unsafe_code)]

fn main() {
    println!(
        "zenfy {} (protocol {})",
        zenfy_core::VERSION,
        zenfy_core::protocol_version()
    );
}
