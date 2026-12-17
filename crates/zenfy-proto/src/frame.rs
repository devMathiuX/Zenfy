//! Control frame envelope (ADR 0003, PROTOCOL.md §5.1).
//!
//! ```text
//! u32  length   (big-endian, bytes after this field, ≤ MAX_CONTROL_FRAME_LEN)
//! u16  msg_type (big-endian)
//! u8   flags    (bit 0 = OPTIONAL, other bits reserved and must be 0)
//! ...  body     (postcard)
//! ```

use serde::Serialize;
use serde::de::DeserializeOwned;

use crate::MAX_CONTROL_FRAME_LEN;
use crate::message::{Message, msg_type};

/// Length of the `msg_type` + `flags` header that follows the length prefix.
pub const FRAME_HEADER_LEN: usize = 3;

const FLAG_OPTIONAL: u8 = 0b0000_0001;

/// Errors produced while encoding or decoding control frames.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum FrameError {
    /// The length prefix exceeds [`MAX_CONTROL_FRAME_LEN`] or is too small.
    #[error("invalid frame length {0}")]
    Length(u32),
    /// A reserved flag bit is set.
    #[error("reserved flag bits set: {0:#04x}")]
    ReservedFlags(u8),
    /// An unknown message type without the OPTIONAL flag.
    #[error("unknown required message type {0:#06x}")]
    UnknownType(u16),
    /// The postcard body failed to decode, or had trailing bytes.
    #[error("malformed message body")]
    Body,
    /// The message decoded but violates a protocol limit.
    #[error("protocol limit violated: {0}")]
    Limit(&'static str),
    /// The message could not be encoded.
    #[error("message could not be encoded")]
    Encode,
}

fn body<T: Serialize>(v: &T) -> Result<Vec<u8>, FrameError> {
    postcard::to_allocvec(v).map_err(|_| FrameError::Encode)
}

/// Encodes a message as a complete frame, including the length prefix.
///
/// # Errors
/// Fails if the message violates a protocol limit or is too large for a frame.
pub fn encode(msg: &Message) -> Result<Vec<u8>, FrameError> {
    msg.validate().map_err(FrameError::Limit)?;
    let payload = match msg {
        Message::Hello(m) => body(m)?,
        Message::PairCommit(m) => body(m)?,
        Message::PairNonce(m) => body(m)?,
        Message::PairReveal(m) => body(m)?,
        Message::PairResult(m) => body(m)?,
        Message::Offer(m) => body(m)?,
        Message::Answer(m) => body(m)?,
        Message::ItemDone(m) => body(m)?,
        Message::ItemAck(m) => body(m)?,
        Message::SessionDone(m) => body(m)?,
        Message::Cancel(m) => body(m)?,
    };
    let len = u32::try_from(FRAME_HEADER_LEN + payload.len()).map_err(|_| FrameError::Encode)?;
    if len > MAX_CONTROL_FRAME_LEN {
        return Err(FrameError::Length(len));
    }
    let mut out = Vec::with_capacity(4 + len as usize);
    out.extend_from_slice(&len.to_be_bytes());
    out.extend_from_slice(&msg.msg_type().to_be_bytes());
    out.push(0); // every v1 message is required
    out.extend_from_slice(&payload);
    Ok(out)
}

/// Validates a frame's 4-byte length prefix and returns how many bytes follow.
///
/// Call this before allocating a buffer for the rest of the frame.
///
/// # Errors
/// Fails if the length is smaller than the header or above the cap.
pub fn frame_len(prefix: [u8; 4]) -> Result<usize, FrameError> {
    let len = u32::from_be_bytes(prefix);
    if len > MAX_CONTROL_FRAME_LEN || (len as usize) < FRAME_HEADER_LEN {
        return Err(FrameError::Length(len));
    }
    Ok(len as usize)
}

fn parse<T: DeserializeOwned>(bytes: &[u8]) -> Result<T, FrameError> {
    match postcard::take_from_bytes::<T>(bytes) {
        Ok((v, [])) => Ok(v),
        _ => Err(FrameError::Body),
    }
}

/// Decodes the bytes that follow the length prefix.
///
/// Returns `Ok(None)` for an unknown message type flagged OPTIONAL, which the
/// caller must skip.
///
/// # Errors
/// Fails on reserved flags, unknown required types, malformed bodies or
/// violated limits. All of these are fatal protocol errors.
pub fn decode_body(frame: &[u8]) -> Result<Option<Message>, FrameError> {
    use msg_type as t;
    if frame.len() < FRAME_HEADER_LEN {
        return Err(FrameError::Length(
            u32::try_from(frame.len()).unwrap_or(u32::MAX),
        ));
    }
    let ty = u16::from_be_bytes([frame[0], frame[1]]);
    let flags = frame[2];
    if flags & !FLAG_OPTIONAL != 0 {
        return Err(FrameError::ReservedFlags(flags));
    }
    let b = &frame[FRAME_HEADER_LEN..];
    let msg = match ty {
        t::HELLO => Message::Hello(parse(b)?),
        t::PAIR_COMMIT => Message::PairCommit(parse(b)?),
        t::PAIR_NONCE => Message::PairNonce(parse(b)?),
        t::PAIR_REVEAL => Message::PairReveal(parse(b)?),
        t::PAIR_RESULT => Message::PairResult(parse(b)?),
        t::OFFER => Message::Offer(parse(b)?),
        t::ANSWER => Message::Answer(parse(b)?),
        t::ITEM_DONE => Message::ItemDone(parse(b)?),
        t::ITEM_ACK => Message::ItemAck(parse(b)?),
        t::SESSION_DONE => Message::SessionDone(parse(b)?),
        t::CANCEL => Message::Cancel(parse(b)?),
        _ if flags & FLAG_OPTIONAL != 0 => return Ok(None),
        _ => return Err(FrameError::UnknownType(ty)),
    };
    msg.validate().map_err(FrameError::Limit)?;
    Ok(Some(msg))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::message::*;
    use crate::{DeviceId, DeviceType, PROTOCOL_VERSION};
    use proptest::prelude::*;

    fn hello() -> Message {
        Message::Hello(Hello {
            version: PROTOCOL_VERSION,
            id: DeviceId([3; 16]),
            name: "Quiet Maple".into(),
            dtype: DeviceType::Laptop,
            caps: vec![cap::RESUME],
            pair_required: false,
            ext: vec![],
        })
    }

    fn round_trip(msg: &Message) -> Message {
        let bytes = encode(msg).expect("encode");
        let len = frame_len(bytes[..4].try_into().expect("prefix")).expect("len");
        assert_eq!(len, bytes.len() - 4);
        decode_body(&bytes[4..])
            .expect("decode")
            .expect("known type")
    }

    #[test]
    fn hello_round_trips() {
        let m = hello();
        assert_eq!(round_trip(&m), m);
    }

    #[test]
    fn unknown_optional_type_is_skipped() {
        let frame = [0x7f, 0x01, FLAG_OPTIONAL, 1, 2, 3];
        assert_eq!(decode_body(&frame), Ok(None));
    }

    #[test]
    fn unknown_required_type_is_rejected() {
        let frame = [0x7f, 0x01, 0, 1, 2, 3];
        assert_eq!(decode_body(&frame), Err(FrameError::UnknownType(0x7f01)));
    }

    #[test]
    fn reserved_flags_are_rejected() {
        let mut bytes = encode(&hello()).expect("encode");
        bytes[6] = 0b10;
        assert_eq!(decode_body(&bytes[4..]), Err(FrameError::ReservedFlags(2)));
    }

    #[test]
    fn trailing_bytes_are_rejected() {
        let mut bytes = encode(&hello()).expect("encode");
        bytes.push(0);
        assert_eq!(decode_body(&bytes[4..]), Err(FrameError::Body));
    }

    #[test]
    fn oversize_length_is_rejected_before_allocation() {
        let too_big = (MAX_CONTROL_FRAME_LEN + 1).to_be_bytes();
        assert!(frame_len(too_big).is_err());
        assert!(frame_len([0, 0, 0, 2]).is_err());
    }

    #[test]
    fn required_unknown_extension_is_rejected() {
        let m = Message::SessionDone(SessionDone {
            ext: vec![Extension {
                id: 9,
                optional: false,
                data: vec![],
            }],
        });
        assert!(matches!(encode(&m), Err(FrameError::Limit(_))));
        let ok = Message::SessionDone(SessionDone {
            ext: vec![Extension {
                id: 9,
                optional: true,
                data: vec![1],
            }],
        });
        assert_eq!(round_trip(&ok), ok);
    }

    #[test]
    fn offer_limits_are_enforced() {
        let item = |id| OfferItem {
            id,
            rel_path: "a.txt".into(),
            size: 1,
            mtime: None,
            mime: None,
            kind: ItemKind::File,
            text: None,
            ext: vec![],
        };
        let dup = Message::Offer(Offer {
            session_id: [0; 16],
            items: vec![item(1), item(1)],
            ext: vec![],
        });
        assert!(encode(&dup).is_err());
        let empty = Message::Offer(Offer {
            session_id: [0; 16],
            items: vec![],
            ext: vec![],
        });
        assert!(encode(&empty).is_err());
        let reserved = Message::Offer(Offer {
            session_id: [0; 16],
            items: vec![item(crate::BATCH_STREAM_ID)],
            ext: vec![],
        });
        assert!(encode(&reserved).is_err());
    }

    fn arb_item() -> impl Strategy<Value = OfferItem> {
        (
            0..crate::BATCH_STREAM_ID,
            ".{0,40}",
            any::<u64>(),
            any::<Option<u64>>(),
            0..3u8,
            ".{0,64}",
        )
            .prop_map(|(id, rel_path, size, mtime, kind, text)| {
                let (kind, text) = match kind {
                    0 => (ItemKind::File, None),
                    1 => (ItemKind::Dir, None),
                    _ => (ItemKind::Text, Some(text)),
                };
                OfferItem {
                    id,
                    rel_path,
                    size,
                    mtime,
                    mime: None,
                    kind,
                    text,
                    ext: vec![],
                }
            })
    }

    proptest! {
        #[test]
        fn offers_round_trip(items in proptest::collection::vec(arb_item(), 1..20), sid in any::<[u8; 16]>()) {
            let mut seen = std::collections::HashSet::new();
            let items: Vec<_> = items.into_iter().filter(|i| seen.insert(i.id)).collect();
            let m = Message::Offer(Offer { session_id: sid, items, ext: vec![] });
            prop_assert_eq!(round_trip(&m), m);
        }

        #[test]
        fn decoder_never_panics(bytes in proptest::collection::vec(any::<u8>(), 0..512)) {
            let _ = decode_body(&bytes);
        }

        #[test]
        fn decoder_never_panics_on_known_types(ty in prop::sample::select(vec![
            msg_type::HELLO, msg_type::OFFER, msg_type::ANSWER, msg_type::ITEM_DONE, msg_type::CANCEL,
        ]), body in proptest::collection::vec(any::<u8>(), 0..512)) {
            let mut frame = ty.to_be_bytes().to_vec();
            frame.push(0);
            frame.extend(body);
            let _ = decode_body(&frame);
        }
    }
}
