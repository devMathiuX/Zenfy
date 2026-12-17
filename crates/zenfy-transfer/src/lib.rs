//! QUIC endpoint, sessions, and the send/receive engine with resume.
//!
//! The engine follows `docs/PROTOCOL.md`: a control stream carries framed
//! messages; each accepted file travels on its own unidirectional stream, with
//! a bounded number in flight. Reads, hashing and writes run on blocking
//! threads and are overlapped with network I/O through bounded channels.

#![forbid(unsafe_code)]

mod control;
mod endpoint;
mod items;
mod part;
mod receive;
mod send;
mod session;
mod tls;

pub use endpoint::{Endpoint, Incoming, PeerConnection, Tuning};
pub use items::{SendItem, SendSource, collect_items, text_item};
pub use receive::{ReceiveOptions, receive};
pub use send::{SendOptions, send};
pub use session::{
    Canceller, Delegate, IncomingItem, LocalInfo, OfferDecision, PeerDecision, PeerInfo, Role,
    SessionError, SessionEvent, SessionOutcome,
};
pub use tls::cert_fingerprint;

/// Errors from the endpoint layer.
#[derive(Debug, thiserror::Error)]
pub enum TransferError {
    /// Socket or file I/O failed.
    #[error("I/O error: {0}")]
    Io(#[from] std::io::Error),
    /// TLS configuration failed.
    #[error("TLS configuration failed: {0}")]
    Tls(String),
    /// No async runtime available.
    #[error("no Tokio runtime")]
    NoRuntime,
    /// The connection attempt could not start.
    #[error("connect failed: {0}")]
    Connect(#[from] quinn::ConnectError),
    /// The connection failed.
    #[error("connection failed: {0}")]
    Connection(#[from] quinn::ConnectionError),
    /// The peer presented no usable certificate.
    #[error("peer presented no Ed25519 certificate")]
    NoPeerCertificate,
    /// The peer's fingerprint does not match the pinned one.
    #[error("peer fingerprint does not match")]
    FingerprintMismatch,
}

/// Default number of data streams in flight per session (ADR 0006).
pub const DEFAULT_PARALLEL_STREAMS: usize = 8;

/// Size of read/write chunks on data streams.
pub const CHUNK_SIZE: usize = 1 << 20;
