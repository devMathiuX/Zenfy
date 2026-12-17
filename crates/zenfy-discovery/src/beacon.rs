//! Signed multicast beacon packets (PROTOCOL.md §3.2). Pure encode/decode.

use serde::{Deserialize, Serialize};
use zenfy_crypto::{Identity, fingerprint_of, verify};
use zenfy_proto::{DeviceId, DeviceType, MAX_DEVICE_NAME_LEN};

/// Magic bytes at the start of every beacon.
pub const MAGIC: [u8; 4] = *b"ZNFY";
/// Largest beacon accepted or sent.
pub const MAX_BEACON_LEN: usize = 512;
const HEADER_LEN: usize = 8;
const SIG_LEN: usize = 64;
/// Beacons whose timestamp differs from local time by more than this are dropped.
pub const MAX_CLOCK_SKEW_SECS: u64 = 120;

/// Announce or goodbye.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BeaconKind {
    /// The device is available.
    Announce,
    /// The device is leaving.
    Goodbye,
}

/// Beacon body.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Beacon {
    /// Device ID.
    pub id: DeviceId,
    /// Device name.
    pub name: String,
    /// Device type.
    pub dtype: DeviceType,
    /// QUIC port.
    pub port: u16,
    /// Ed25519 public key (binds `id` and the signature).
    pub pubkey: [u8; 32],
    /// Unix seconds when sent.
    pub ts: u64,
}

/// Why a beacon was dropped.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum BeaconError {
    /// Too short, too long, wrong magic, version or lengths.
    #[error("malformed beacon")]
    Malformed,
    /// Another protocol major version.
    #[error("unsupported beacon version {0}")]
    Version(u8),
    /// `id` is not derived from `pubkey`, or the signature is wrong.
    #[error("bad identity or signature")]
    Signature,
    /// Timestamp too far from local time.
    #[error("stale beacon")]
    Stale,
}

/// Encodes and signs a beacon.
///
/// # Errors
/// Fails if the body does not fit in [`MAX_BEACON_LEN`].
pub fn encode(
    identity: &Identity,
    kind: BeaconKind,
    beacon: &Beacon,
) -> Result<Vec<u8>, BeaconError> {
    let body = postcard::to_allocvec(beacon).map_err(|_| BeaconError::Malformed)?;
    let body_len = u16::try_from(body.len()).map_err(|_| BeaconError::Malformed)?;
    let mut out = Vec::with_capacity(HEADER_LEN + body.len() + SIG_LEN);
    out.extend_from_slice(&MAGIC);
    out.push(u8::try_from(zenfy_proto::PROTOCOL_VERSION.0).unwrap_or(u8::MAX));
    out.push(match kind {
        BeaconKind::Announce => 0,
        BeaconKind::Goodbye => 1,
    });
    out.extend_from_slice(&body_len.to_be_bytes());
    out.extend_from_slice(&body);
    let sig = identity.sign(&out);
    out.extend_from_slice(&sig);
    if out.len() > MAX_BEACON_LEN {
        return Err(BeaconError::Malformed);
    }
    Ok(out)
}

/// Decodes and verifies a beacon received at local time `now` (Unix seconds).
///
/// # Errors
/// Fails on malformed, unsigned, mis-bound or stale packets.
pub fn decode(packet: &[u8], now: u64) -> Result<(BeaconKind, Beacon), BeaconError> {
    if packet.len() > MAX_BEACON_LEN || packet.len() < HEADER_LEN + SIG_LEN || packet[..4] != MAGIC
    {
        return Err(BeaconError::Malformed);
    }
    if u16::from(packet[4]) != zenfy_proto::PROTOCOL_VERSION.0 {
        return Err(BeaconError::Version(packet[4]));
    }
    let kind = match packet[5] {
        0 => BeaconKind::Announce,
        1 => BeaconKind::Goodbye,
        _ => return Err(BeaconError::Malformed),
    };
    let body_len = usize::from(u16::from_be_bytes([packet[6], packet[7]]));
    if HEADER_LEN + body_len + SIG_LEN != packet.len() {
        return Err(BeaconError::Malformed);
    }
    let (signed, sig) = packet.split_at(HEADER_LEN + body_len);
    let beacon: Beacon = match postcard::take_from_bytes(&signed[HEADER_LEN..]) {
        Ok((b, [])) => b,
        _ => return Err(BeaconError::Malformed),
    };
    if beacon.name.len() > MAX_DEVICE_NAME_LEN || beacon.name.chars().any(char::is_control) {
        return Err(BeaconError::Malformed);
    }
    if fingerprint_of(&beacon.pubkey).device_id() != beacon.id
        || !verify(&beacon.pubkey, signed, sig)
    {
        return Err(BeaconError::Signature);
    }
    if beacon.ts.abs_diff(now) > MAX_CLOCK_SKEW_SECS {
        return Err(BeaconError::Stale);
    }
    Ok((kind, beacon))
}

#[cfg(test)]
mod tests {
    use super::*;
    use proptest::prelude::*;

    fn sample(id: &Identity) -> Beacon {
        Beacon {
            id: id.device_id(),
            name: "Still River".into(),
            dtype: DeviceType::Phone,
            port: 52790,
            pubkey: id.public_key(),
            ts: 1000,
        }
    }

    #[test]
    fn round_trips_and_verifies() {
        let id = Identity::generate().expect("id");
        let pkt = encode(&id, BeaconKind::Announce, &sample(&id)).expect("encode");
        assert!(pkt.len() <= MAX_BEACON_LEN);
        assert_eq!(decode(&pkt, 1010), Ok((BeaconKind::Announce, sample(&id))));
    }

    #[test]
    fn tampering_breaks_the_signature() {
        let id = Identity::generate().expect("id");
        let mut pkt = encode(&id, BeaconKind::Announce, &sample(&id)).expect("encode");
        let i = HEADER_LEN + 20;
        pkt[i] ^= 1;
        assert!(decode(&pkt, 1000).is_err());
    }

    #[test]
    fn foreign_key_cannot_claim_an_id() {
        let me = Identity::generate().expect("id");
        let other = Identity::generate().expect("id");
        let mut b = sample(&me);
        b.id = other.device_id();
        let pkt = encode(&me, BeaconKind::Announce, &b).expect("encode");
        assert_eq!(decode(&pkt, 1000), Err(BeaconError::Signature));
    }

    #[test]
    fn stale_beacons_are_dropped() {
        let id = Identity::generate().expect("id");
        let pkt = encode(&id, BeaconKind::Goodbye, &sample(&id)).expect("encode");
        assert_eq!(
            decode(&pkt, 1000 + MAX_CLOCK_SKEW_SECS + 1),
            Err(BeaconError::Stale)
        );
    }

    proptest! {
        #[test]
        fn decoder_never_panics(bytes in proptest::collection::vec(any::<u8>(), 0..600)) {
            let _ = decode(&bytes, 0);
        }

        #[test]
        fn decoder_never_panics_with_valid_magic(body in proptest::collection::vec(any::<u8>(), 0..400), len in any::<u16>()) {
            let mut pkt = MAGIC.to_vec();
            pkt.extend([1, 0]);
            pkt.extend(len.to_be_bytes());
            pkt.extend(body);
            let _ = decode(&pkt, 0);
        }
    }
}
