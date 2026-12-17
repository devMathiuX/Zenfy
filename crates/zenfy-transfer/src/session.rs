//! Types shared by the sender and receiver, plus the pairing exchange.

use std::future::Future;
use std::net::SocketAddr;
use std::path::PathBuf;

use quinn::{RecvStream, SendStream};
use tokio::sync::watch;
use zenfy_crypto::PairingCode;
use zenfy_proto::{
    DeviceId, DeviceType, Fingerprint, Hello, ItemKind, Message, PairCommit, PairNonce, PairResult,
    PairReveal, cancel_reason,
};

use crate::control::{read_msg, write_msg};

/// Which side of a session this node plays.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Role {
    /// Opened the connection and offers items.
    Sender,
    /// Accepted the connection and receives items.
    Receiver,
}

/// What we know about the peer after the `Hello` exchange.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PeerInfo {
    /// Device ID (verified against the certificate).
    pub id: DeviceId,
    /// Fingerprint proven by the TLS handshake.
    pub fingerprint: Fingerprint,
    /// Display name (untrusted text).
    pub name: String,
    /// Device type.
    pub dtype: DeviceType,
    /// Protocol version.
    pub version: (u16, u16, u16),
    /// Capability codes.
    pub caps: Vec<u16>,
    /// Remote address.
    pub addr: SocketAddr,
}

/// The delegate's verdict on a peer after `Hello`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PeerDecision {
    /// Continue without pairing (peer is trusted, or a one-off transfer).
    Proceed,
    /// Run the pairing exchange first.
    Pair,
    /// Refuse the session with the given [`cancel_reason`] code.
    Reject(u16),
}

/// One item of an incoming offer, after path sanitization.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct IncomingItem {
    /// Item ID.
    pub id: u32,
    /// Original relative path from the sender (for display).
    pub rel_path: String,
    /// Kind.
    pub kind: ItemKind,
    /// Size in bytes.
    pub size: u64,
    /// MIME hint.
    pub mime: Option<String>,
    /// Inline text, for text items.
    pub text: Option<String>,
    /// `false` if the path was rejected; such items are never accepted.
    pub path_ok: bool,
}

/// The receiver delegate's decision on an offer.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum OfferDecision {
    /// Accept these item IDs (invalid ones are dropped).
    Accept(Vec<u32>),
    /// Decline everything.
    Decline,
}

/// Progress and results reported during a session.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SessionEvent {
    /// Bytes moved for one item (sent or received, including resumed bytes).
    Progress {
        /// Item ID.
        item_id: u32,
        /// Bytes done.
        done: u64,
        /// Item size.
        total: u64,
    },
    /// An item finished and was verified.
    ItemCompleted {
        /// Item ID.
        item_id: u32,
        /// Final path (receiver) or `None` (sender, text).
        path: Option<PathBuf>,
    },
    /// An item failed.
    ItemFailed {
        /// Item ID.
        item_id: u32,
        /// A [`cancel_reason`] code.
        reason: u16,
    },
    /// A text item was received.
    TextReceived {
        /// Item ID.
        item_id: u32,
        /// The text.
        text: String,
    },
}

/// Application hooks for decisions and progress.
///
/// Decisions are async so the app can wait for the user; events are sync and
/// must be cheap (e.g. forward to a channel).
pub trait Delegate: Send + Sync + 'static {
    /// Decides how to treat a peer after `Hello`.
    fn on_peer(&self, role: Role, peer: &PeerInfo) -> impl Future<Output = PeerDecision> + Send;
    /// Shows the pairing code and returns whether the user confirmed it matches.
    fn confirm_code(
        &self,
        peer: &PeerInfo,
        code: &PairingCode,
    ) -> impl Future<Output = bool> + Send;
    /// Called when both users confirmed: the peer should now be trusted.
    fn on_paired(&self, peer: &PeerInfo);
    /// Receiver only: decides on an offer. `paired` is true when the pairing
    /// exchange completed in this session; the delegate knows whether the peer
    /// was already trusted.
    fn on_offer(
        &self,
        peer: &PeerInfo,
        items: &[IncomingItem],
        paired: bool,
    ) -> impl Future<Output = OfferDecision> + Send;
    /// Progress and per-item results.
    fn on_event(&self, event: SessionEvent);
}

/// How a session ended without an error.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SessionOutcome {
    /// The peer.
    pub peer: PeerInfo,
    /// Items that completed.
    pub completed: Vec<u32>,
    /// Items that failed, with a [`cancel_reason`] code.
    pub failed: Vec<(u32, u16)>,
    /// Total payload bytes moved over the network.
    pub bytes: u64,
}

/// Errors that end a session.
#[derive(Debug, thiserror::Error)]
pub enum SessionError {
    /// The connection was lost or closed unexpectedly.
    #[error("connection lost: {0}")]
    Connection(#[from] quinn::ConnectionError),
    /// A stream failed.
    #[error("stream error: {0}")]
    Stream(String),
    /// The peer violated the protocol.
    #[error("protocol error: {0}")]
    Protocol(String),
    /// The peer speaks an incompatible protocol version.
    #[error("incompatible protocol version {0:?}")]
    Incompatible((u16, u16, u16)),
    /// The peer's `Hello.id` does not match its certificate.
    #[error("peer identity does not match its certificate")]
    IdentityMismatch,
    /// The peer declined the offer.
    #[error("declined")]
    Declined,
    /// Pairing failed or a user rejected the code.
    #[error("pairing failed")]
    PairingFailed,
    /// The session was cancelled.
    #[error("cancelled (reason {reason}, by peer: {by_peer})")]
    Cancelled {
        /// A [`cancel_reason`] code.
        reason: u16,
        /// Whether the peer cancelled.
        by_peer: bool,
    },
    /// A timeout expired.
    #[error("timed out")]
    Timeout,
    /// Local file I/O failed.
    #[error("I/O error: {0}")]
    Io(#[from] std::io::Error),
}

impl SessionError {
    pub(crate) fn from_read_exact(e: quinn::ReadExactError) -> Self {
        match e {
            quinn::ReadExactError::FinishedEarly(_) => Self::Protocol("stream ended early".into()),
            quinn::ReadExactError::ReadError(quinn::ReadError::ConnectionLost(c)) => {
                Self::from_conn(c)
            }
            quinn::ReadExactError::ReadError(r) => Self::Stream(r.to_string()),
        }
    }

    /// Maps an application close by the peer to a cancellation.
    pub(crate) fn from_conn(e: quinn::ConnectionError) -> Self {
        if let quinn::ConnectionError::ApplicationClosed(ref close) = e {
            let code = u16::try_from(close.error_code.into_inner()).unwrap_or(0);
            if code != 0 {
                return Self::Cancelled {
                    reason: code,
                    by_peer: true,
                };
            }
        }
        Self::Connection(e)
    }
}

/// Cancels a running session from another task.
#[derive(Debug, Clone)]
pub struct Canceller(watch::Sender<Option<u16>>);

impl Canceller {
    /// Creates a canceller and the receiver to pass in session options.
    #[must_use]
    pub fn new() -> (Self, watch::Receiver<Option<u16>>) {
        let (tx, rx) = watch::channel(None);
        (Self(tx), rx)
    }

    /// Cancels with [`cancel_reason::USER`].
    pub fn cancel(&self) {
        let _ = self.0.send(Some(cancel_reason::USER));
    }
}

/// Resolves when the canceller fires; never resolves if it was dropped unfired.
pub(crate) async fn cancelled(rx: &mut watch::Receiver<Option<u16>>) -> u16 {
    loop {
        if let Some(r) = *rx.borrow_and_update() {
            return r;
        }
        if rx.changed().await.is_err() {
            std::future::pending::<()>().await;
        }
    }
}

/// Builds [`PeerInfo`] from a received `Hello`, checking version and identity.
pub(crate) fn peer_from_hello(
    hello: &Hello,
    fingerprint: Fingerprint,
    addr: SocketAddr,
) -> Result<PeerInfo, SessionError> {
    if !zenfy_proto::is_compatible(hello.version) {
        return Err(SessionError::Incompatible(hello.version));
    }
    if hello.id != fingerprint.device_id() {
        return Err(SessionError::IdentityMismatch);
    }
    Ok(PeerInfo {
        id: hello.id,
        fingerprint,
        name: hello.name.clone(),
        dtype: hello.dtype,
        version: hello.version,
        caps: hello.caps.clone(),
        addr,
    })
}

/// Initiator side of pairing (ADR 0004). Returns `Ok(())` if both users confirmed.
pub(crate) async fn pair_as_initiator<D: Delegate>(
    send: &mut SendStream,
    recv: &mut RecvStream,
    local: Fingerprint,
    peer: &PeerInfo,
    delegate: &D,
) -> Result<(), SessionError> {
    let nonce_a: [u8; 32] =
        zenfy_crypto::random_bytes().map_err(|e| SessionError::Protocol(e.to_string()))?;
    let commitment = zenfy_crypto::commitment(&local, &peer.fingerprint, &nonce_a);
    write_msg(
        send,
        &Message::PairCommit(PairCommit {
            commitment,
            ext: vec![],
        }),
    )
    .await?;
    let Message::PairNonce(PairNonce { nonce: nonce_b, .. }) = read_msg(recv).await? else {
        return Err(SessionError::Protocol("expected PairNonce".into()));
    };
    write_msg(
        send,
        &Message::PairReveal(PairReveal {
            nonce: nonce_a,
            ext: vec![],
        }),
    )
    .await?;
    let code = zenfy_crypto::pairing_code(&local, &peer.fingerprint, &nonce_a, &nonce_b);
    finish_pairing(send, recv, peer, &code, delegate).await
}

/// Responder side of pairing, after `PairCommit` was read.
pub(crate) async fn pair_as_responder<D: Delegate>(
    send: &mut SendStream,
    recv: &mut RecvStream,
    local: Fingerprint,
    peer: &PeerInfo,
    commitment: [u8; 32],
    delegate: &D,
) -> Result<(), SessionError> {
    let nonce_b: [u8; 32] =
        zenfy_crypto::random_bytes().map_err(|e| SessionError::Protocol(e.to_string()))?;
    write_msg(
        send,
        &Message::PairNonce(PairNonce {
            nonce: nonce_b,
            ext: vec![],
        }),
    )
    .await?;
    let Message::PairReveal(PairReveal { nonce: nonce_a, .. }) = read_msg(recv).await? else {
        return Err(SessionError::Protocol("expected PairReveal".into()));
    };
    if !zenfy_crypto::verify_commitment(&peer.fingerprint, &local, &nonce_a, &commitment) {
        return Err(SessionError::PairingFailed);
    }
    let code = zenfy_crypto::pairing_code(&peer.fingerprint, &local, &nonce_a, &nonce_b);
    finish_pairing(send, recv, peer, &code, delegate).await
}

async fn finish_pairing<D: Delegate>(
    send: &mut SendStream,
    recv: &mut RecvStream,
    peer: &PeerInfo,
    code: &PairingCode,
    delegate: &D,
) -> Result<(), SessionError> {
    let confirmed = delegate.confirm_code(peer, code).await;
    write_msg(
        send,
        &Message::PairResult(PairResult {
            confirmed,
            ext: vec![],
        }),
    )
    .await?;
    let Message::PairResult(theirs) = read_msg(recv).await? else {
        return Err(SessionError::Protocol("expected PairResult".into()));
    };
    if confirmed && theirs.confirmed {
        delegate.on_paired(peer);
        Ok(())
    } else {
        Err(SessionError::PairingFailed)
    }
}

/// Our own identity, as announced in `Hello`.
#[derive(Debug, Clone)]
pub struct LocalInfo {
    /// Our fingerprint (from our identity).
    pub fingerprint: Fingerprint,
    /// Our display name.
    pub name: String,
    /// Our device type.
    pub dtype: DeviceType,
}

impl LocalInfo {
    pub(crate) fn to_hello(&self, pair_required: bool) -> Message {
        Message::Hello(Hello {
            version: zenfy_proto::PROTOCOL_VERSION,
            id: self.fingerprint.device_id(),
            name: self.name.clone(),
            dtype: self.dtype,
            caps: vec![zenfy_proto::cap::RESUME, zenfy_proto::cap::BATCH],
            pair_required,
            ext: vec![],
        })
    }
}

/// Closes the connection with a cancel reason as the application error code
/// (PROTOCOL.md §5.3: equivalent to `Cancel { reason }`).
pub(crate) fn close_with(conn: &quinn::Connection, reason: u16) {
    conn.close(u32::from(reason).into(), b"cancel");
}
