//! Data stream header (PROTOCOL.md §7).

/// Length in bytes of a [`StreamHeader`] on the wire.
pub const STREAM_HEADER_LEN: usize = 12;

/// `item_id` that marks a batch stream (PROTOCOL.md §7.1). Its `offset`
/// field holds the number of files that follow.
pub const BATCH_STREAM_ID: u32 = u32::MAX;

/// Largest file a sender may put on a batch stream. Receivers reject larger
/// records, which bounds the memory one record can take.
pub const BATCH_MAX_FILE: u64 = 256 * 1024;

/// Header at the start of every unidirectional data stream.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct StreamHeader {
    /// The item this stream carries.
    pub item_id: u32,
    /// Offset of the first byte that follows (0, or the resume offset).
    pub offset: u64,
}

impl StreamHeader {
    /// Encodes the header (big-endian).
    #[must_use]
    pub fn encode(&self) -> [u8; STREAM_HEADER_LEN] {
        let mut out = [0u8; STREAM_HEADER_LEN];
        out[..4].copy_from_slice(&self.item_id.to_be_bytes());
        out[4..].copy_from_slice(&self.offset.to_be_bytes());
        out
    }

    /// Decodes a header.
    #[must_use]
    pub fn decode(bytes: &[u8; STREAM_HEADER_LEN]) -> Self {
        let mut id = [0u8; 4];
        let mut off = [0u8; 8];
        id.copy_from_slice(&bytes[..4]);
        off.copy_from_slice(&bytes[4..]);
        Self {
            item_id: u32::from_be_bytes(id),
            offset: u64::from_be_bytes(off),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use proptest::prelude::*;

    proptest! {
        #[test]
        fn round_trips(item_id in any::<u32>(), offset in any::<u64>()) {
            let h = StreamHeader { item_id, offset };
            prop_assert_eq!(StreamHeader::decode(&h.encode()), h);
        }
    }
}
