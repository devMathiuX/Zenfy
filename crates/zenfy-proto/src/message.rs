//! Control-stream messages (PROTOCOL.md §5.2).

use serde::{Deserialize, Serialize};

use crate::{
    DeviceId, DeviceType, MAX_CAPS, MAX_DEVICE_NAME_LEN, MAX_EXTENSIONS, MAX_INLINE_TEXT_LEN,
    MAX_ITEMS_PER_OFFER, MAX_PATH_LEN,
};

/// A forward-compatible extension attached to any message (ADR 0003).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Extension {
    /// Extension identifier.
    pub id: u16,
    /// Whether a receiver that does not know `id` may ignore it.
    pub optional: bool,
    /// Opaque extension payload.
    pub data: Vec<u8>,
}

/// Capability codes exchanged in [`Hello::caps`]. Unknown codes are ignored.
pub mod cap {
    /// Resume of partial files.
    pub const RESUME: u16 = 1;
    /// Optional zstd compression of data streams.
    pub const ZSTD: u16 = 2;
    /// Clipboard items.
    pub const CLIPBOARD: u16 = 3;
    /// Batch data streams: many small files on one stream (PROTOCOL.md §7.1).
    pub const BATCH: u16 = 4;
}

/// Why a session or item was cancelled. Unknown codes are kept as-is.
pub mod cancel_reason {
    /// The user cancelled.
    pub const USER: u16 = 1;
    /// The receiver declined the offer.
    pub const DECLINED: u16 = 2;
    /// A peer did not answer in time.
    pub const TIMEOUT: u16 = 3;
    /// Not enough disk space on the receiver.
    pub const DISK_FULL: u16 = 4;
    /// A protocol violation was detected.
    pub const PROTOCOL: u16 = 5;
    /// An integrity check failed.
    pub const INTEGRITY: u16 = 6;
    /// The peer's fingerprint changed and needs re-verification.
    pub const FINGERPRINT_CHANGED: u16 = 7;
    /// The offer exceeded a size or count limit.
    pub const TOO_LARGE: u16 = 8;
    /// Too many offers in a short time.
    pub const RATE_LIMITED: u16 = 9;
    /// The receiver could not write the file.
    pub const IO: u16 = 10;
    /// Pairing was rejected or the codes did not match.
    pub const PAIRING_FAILED: u16 = 11;
}

/// First message on the control stream, sent by both sides.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Hello {
    /// Sender's protocol version (semver).
    pub version: (u16, u16, u16),
    /// Sender's device ID. Must match its certificate.
    pub id: DeviceId,
    /// Sender's display name.
    pub name: String,
    /// Sender's device type.
    pub dtype: DeviceType,
    /// Capability codes (see [`cap`]).
    pub caps: Vec<u16>,
    /// Receiver only: the initiator must run pairing before offering (the
    /// receiver does not trust it, or its fingerprint changed). Always `false`
    /// in the initiator's `Hello`.
    pub pair_required: bool,
    /// Extensions.
    pub ext: Vec<Extension>,
}

/// Pairing step 1: the initiator's commitment to its nonce.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PairCommit {
    /// `BLAKE3-derive-key("zenfy-pair-commit-v1", fA ‖ fB ‖ nA)`.
    pub commitment: [u8; 32],
    /// Extensions.
    pub ext: Vec<Extension>,
}

/// Pairing step 2: the responder's nonce.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PairNonce {
    /// Responder nonce `nB`.
    pub nonce: [u8; 32],
    /// Extensions.
    pub ext: Vec<Extension>,
}

/// Pairing step 3: the initiator reveals its nonce.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PairReveal {
    /// Initiator nonce `nA`.
    pub nonce: [u8; 32],
    /// Extensions.
    pub ext: Vec<Extension>,
}

/// Pairing step 4: whether the local user confirmed the code.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PairResult {
    /// `true` if the user confirmed the codes match.
    pub confirmed: bool,
    /// Extensions.
    pub ext: Vec<Extension>,
}

/// Kind of an offered item.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum ItemKind {
    /// A regular file, sent on its own data stream.
    File,
    /// An (empty) directory.
    Dir,
    /// Inline text.
    Text,
}

/// One item in an [`Offer`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct OfferItem {
    /// Unique within the session.
    pub id: u32,
    /// `/`-separated relative path. Untrusted: sanitized by the receiver.
    pub rel_path: String,
    /// Size in bytes (text: length of `text`).
    pub size: u64,
    /// Modification time, Unix seconds.
    pub mtime: Option<u64>,
    /// MIME type hint.
    pub mime: Option<String>,
    /// Item kind.
    pub kind: ItemKind,
    /// Inline payload for [`ItemKind::Text`].
    pub text: Option<String>,
    /// Extensions.
    pub ext: Vec<Extension>,
}

/// The sender's list of items.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Offer {
    /// Random session identifier.
    pub session_id: [u8; 16],
    /// Offered items.
    pub items: Vec<OfferItem>,
    /// Extensions.
    pub ext: Vec<Extension>,
}

/// The receiver's answer to an [`Offer`]. Empty `accepted` means declined.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Answer {
    /// Session being answered.
    pub session_id: [u8; 16],
    /// Accepted item IDs.
    pub accepted: Vec<u32>,
    /// `(item_id, offset)` to resume partial files from.
    pub resume: Vec<(u32, u64)>,
    /// Extensions.
    pub ext: Vec<Extension>,
}

/// The sender finished writing an item's data stream.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ItemDone {
    /// Item ID.
    pub item_id: u32,
    /// BLAKE3 of the whole file.
    pub blake3: [u8; 32],
    /// Extensions.
    pub ext: Vec<Extension>,
}

/// The receiver's verdict on an item.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ItemAck {
    /// Item ID.
    pub item_id: u32,
    /// Whether the item was stored and verified.
    pub ok: bool,
    /// Failure reason (a [`cancel_reason`] code) when `ok` is false.
    pub error: Option<u16>,
    /// Extensions.
    pub ext: Vec<Extension>,
}

/// The sender has no more items for this session.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SessionDone {
    /// Extensions.
    pub ext: Vec<Extension>,
}

/// Either side aborts the session, or one item.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Cancel {
    /// A [`cancel_reason`] code.
    pub reason: u16,
    /// The item concerned, or `None` for the whole session.
    pub item_id: Option<u32>,
    /// Extensions.
    pub ext: Vec<Extension>,
}

/// Any control-stream message.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Message {
    /// See [`Hello`].
    Hello(Hello),
    /// See [`PairCommit`].
    PairCommit(PairCommit),
    /// See [`PairNonce`].
    PairNonce(PairNonce),
    /// See [`PairReveal`].
    PairReveal(PairReveal),
    /// See [`PairResult`].
    PairResult(PairResult),
    /// See [`Offer`].
    Offer(Offer),
    /// See [`Answer`].
    Answer(Answer),
    /// See [`ItemDone`].
    ItemDone(ItemDone),
    /// See [`ItemAck`].
    ItemAck(ItemAck),
    /// See [`SessionDone`].
    SessionDone(SessionDone),
    /// See [`Cancel`].
    Cancel(Cancel),
}

/// Wire type codes.
pub mod msg_type {
    /// `Hello`.
    pub const HELLO: u16 = 0x0001;
    /// `PairCommit`.
    pub const PAIR_COMMIT: u16 = 0x0010;
    /// `PairNonce`.
    pub const PAIR_NONCE: u16 = 0x0011;
    /// `PairReveal`.
    pub const PAIR_REVEAL: u16 = 0x0012;
    /// `PairResult`.
    pub const PAIR_RESULT: u16 = 0x0013;
    /// `Offer`.
    pub const OFFER: u16 = 0x0020;
    /// `Answer`.
    pub const ANSWER: u16 = 0x0021;
    /// `ItemDone`.
    pub const ITEM_DONE: u16 = 0x0030;
    /// `ItemAck`.
    pub const ITEM_ACK: u16 = 0x0031;
    /// `SessionDone`.
    pub const SESSION_DONE: u16 = 0x0040;
    /// `Cancel`.
    pub const CANCEL: u16 = 0x00F0;
}

impl Message {
    /// Wire type code of this message.
    #[must_use]
    pub fn msg_type(&self) -> u16 {
        use msg_type as t;
        match self {
            Self::Hello(_) => t::HELLO,
            Self::PairCommit(_) => t::PAIR_COMMIT,
            Self::PairNonce(_) => t::PAIR_NONCE,
            Self::PairReveal(_) => t::PAIR_REVEAL,
            Self::PairResult(_) => t::PAIR_RESULT,
            Self::Offer(_) => t::OFFER,
            Self::Answer(_) => t::ANSWER,
            Self::ItemDone(_) => t::ITEM_DONE,
            Self::ItemAck(_) => t::ITEM_ACK,
            Self::SessionDone(_) => t::SESSION_DONE,
            Self::Cancel(_) => t::CANCEL,
        }
    }

    /// Extensions carried by this message.
    #[must_use]
    pub fn extensions(&self) -> &[Extension] {
        match self {
            Self::Hello(m) => &m.ext,
            Self::PairCommit(m) => &m.ext,
            Self::PairNonce(m) => &m.ext,
            Self::PairReveal(m) => &m.ext,
            Self::PairResult(m) => &m.ext,
            Self::Offer(m) => &m.ext,
            Self::Answer(m) => &m.ext,
            Self::ItemDone(m) => &m.ext,
            Self::ItemAck(m) => &m.ext,
            Self::SessionDone(m) => &m.ext,
            Self::Cancel(m) => &m.ext,
        }
    }

    /// Checks the semantic limits of PROTOCOL.md §5.1 and §10.
    ///
    /// # Errors
    /// Returns a description of the first violated limit.
    pub fn validate(&self) -> Result<(), &'static str> {
        check_extensions(self.extensions())?;
        match self {
            Self::Hello(h) => {
                if h.name.len() > MAX_DEVICE_NAME_LEN {
                    return Err("device name too long");
                }
                if h.name.chars().any(char::is_control) {
                    return Err("control character in device name");
                }
                if h.caps.len() > MAX_CAPS {
                    return Err("too many capabilities");
                }
            }
            Self::Offer(o) => {
                if o.items.is_empty() {
                    return Err("empty offer");
                }
                if o.items.len() > MAX_ITEMS_PER_OFFER {
                    return Err("too many items");
                }
                let mut ids = std::collections::HashSet::with_capacity(o.items.len());
                for item in &o.items {
                    check_extensions(&item.ext)?;
                    if !ids.insert(item.id) {
                        return Err("duplicate item id");
                    }
                    if item.id == crate::BATCH_STREAM_ID {
                        return Err("reserved item id");
                    }
                    if item.rel_path.len() > MAX_PATH_LEN {
                        return Err("path too long");
                    }
                    match (item.kind, &item.text) {
                        (ItemKind::Text, Some(t)) if t.len() > MAX_INLINE_TEXT_LEN => {
                            return Err("inline text too long");
                        }
                        (ItemKind::Text, None) => return Err("text item without text"),
                        (ItemKind::File | ItemKind::Dir, Some(_)) => {
                            return Err("inline text on a non-text item");
                        }
                        _ => {}
                    }
                }
            }
            Self::Answer(a)
                if a.accepted.len() > MAX_ITEMS_PER_OFFER
                    || a.resume.len() > MAX_ITEMS_PER_OFFER =>
            {
                return Err("too many items");
            }
            _ => {}
        }
        Ok(())
    }
}

fn check_extensions(ext: &[Extension]) -> Result<(), &'static str> {
    if ext.len() > MAX_EXTENSIONS {
        return Err("too many extensions");
    }
    // Protocol v1.0 defines no extensions, so any required one is unknown.
    if ext.iter().any(|e| !e.optional) {
        return Err("unknown required extension");
    }
    Ok(())
}
