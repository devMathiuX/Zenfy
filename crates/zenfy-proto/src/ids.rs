//! Device identifiers, fingerprints and device types.

use core::fmt;
use core::str::FromStr;

use data_encoding::{BASE32_NOPAD, Encoding};
use serde::{Deserialize, Serialize};

/// Lowercase RFC 4648 base32 without padding.
fn base32() -> Encoding {
    let mut spec = BASE32_NOPAD.specification();
    "abcdefghijklmnopqrstuvwxyz234567".clone_into(&mut spec.symbols);
    spec.encoding().expect("static base32 spec is valid")
}

/// Error parsing a [`DeviceId`] or [`Fingerprint`] from text.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum IdParseError {
    /// The text is not valid base32.
    #[error("not valid base32")]
    Encoding,
    /// The decoded value has the wrong length.
    #[error("expected {expected} bytes, got {got}")]
    Length {
        /// Expected length in bytes.
        expected: usize,
        /// Decoded length in bytes.
        got: usize,
    },
}

fn decode_fixed<const N: usize>(s: &str) -> Result<[u8; N], IdParseError> {
    let cleaned: String = s
        .chars()
        .filter(|c| !c.is_whitespace() && *c != '-')
        .map(|c| c.to_ascii_lowercase())
        .collect();
    let bytes = base32()
        .decode(cleaned.as_bytes())
        .map_err(|_| IdParseError::Encoding)?;
    bytes
        .as_slice()
        .try_into()
        .map_err(|_| IdParseError::Length {
            expected: N,
            got: bytes.len(),
        })
}

/// A device's stable identifier: the first 16 bytes of its [`Fingerprint`].
///
/// Displayed as 26 lowercase base32 characters.
#[derive(Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
pub struct DeviceId(pub [u8; 16]);

impl DeviceId {
    /// Short form for logs and compact UI: the first 8 base32 characters.
    #[must_use]
    pub fn short(&self) -> String {
        let mut s = self.to_string();
        s.truncate(8);
        s
    }
}

impl fmt::Display for DeviceId {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&base32().encode(&self.0))
    }
}

impl fmt::Debug for DeviceId {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "DeviceId({self})")
    }
}

impl FromStr for DeviceId {
    type Err = IdParseError;
    fn from_str(s: &str) -> Result<Self, Self::Err> {
        decode_fixed(s).map(Self)
    }
}

/// A device's public-key fingerprint: `BLAKE3(ed25519_public_key)` (ADR 0008).
#[derive(Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct Fingerprint(pub [u8; 32]);

impl Fingerprint {
    /// The device ID derived from this fingerprint (its first 16 bytes).
    #[must_use]
    pub fn device_id(&self) -> DeviceId {
        let mut id = [0u8; 16];
        id.copy_from_slice(&self.0[..16]);
        DeviceId(id)
    }
}

impl fmt::Display for Fingerprint {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&base32().encode(&self.0))
    }
}

impl fmt::Debug for Fingerprint {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "Fingerprint({self})")
    }
}

impl FromStr for Fingerprint {
    type Err = IdParseError;
    fn from_str(s: &str) -> Result<Self, Self::Err> {
        decode_fixed(s).map(Self)
    }
}

/// Kind of device, used for avatars and the TXT record `t`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, Default)]
#[serde(from = "u8", into = "u8")]
pub enum DeviceType {
    /// A phone.
    Phone,
    /// A tablet.
    Tablet,
    /// A desktop computer.
    Desktop,
    /// A laptop.
    Laptop,
    /// Unknown or not reported.
    #[default]
    Unknown,
}

impl DeviceType {
    /// One-letter code used in mDNS TXT records.
    #[must_use]
    pub fn code(self) -> char {
        match self {
            Self::Phone => 'p',
            Self::Tablet => 't',
            Self::Desktop => 'd',
            Self::Laptop => 'l',
            Self::Unknown => 'u',
        }
    }

    /// Parses a TXT record code. Unknown codes map to [`DeviceType::Unknown`].
    #[must_use]
    pub fn from_code(code: &str) -> Self {
        match code {
            "p" => Self::Phone,
            "t" => Self::Tablet,
            "d" => Self::Desktop,
            "l" => Self::Laptop,
            _ => Self::Unknown,
        }
    }
}

impl From<u8> for DeviceType {
    fn from(v: u8) -> Self {
        match v {
            1 => Self::Phone,
            2 => Self::Tablet,
            3 => Self::Desktop,
            4 => Self::Laptop,
            _ => Self::Unknown,
        }
    }
}

impl From<DeviceType> for u8 {
    fn from(t: DeviceType) -> Self {
        match t {
            DeviceType::Unknown => 0,
            DeviceType::Phone => 1,
            DeviceType::Tablet => 2,
            DeviceType::Desktop => 3,
            DeviceType::Laptop => 4,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn device_id_round_trips_through_text() {
        let id = DeviceId([7; 16]);
        let s = id.to_string();
        assert_eq!(s.len(), 26);
        assert!(
            s.chars()
                .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit())
        );
        assert_eq!(s.parse::<DeviceId>(), Ok(id));
        assert_eq!(s.to_uppercase().parse::<DeviceId>(), Ok(id));
    }

    #[test]
    fn parse_accepts_grouping() {
        let id = DeviceId([0xab; 16]);
        let s = id.to_string();
        let grouped = format!("{} {}-{}", &s[..4], &s[4..10], &s[10..]);
        assert_eq!(grouped.parse::<DeviceId>(), Ok(id));
    }

    #[test]
    fn wrong_length_is_rejected() {
        let fp = Fingerprint([1; 32]).to_string();
        assert!(matches!(
            fp.parse::<DeviceId>(),
            Err(IdParseError::Length { expected: 16, .. })
        ));
        assert_eq!("!!".parse::<DeviceId>(), Err(IdParseError::Encoding));
    }

    #[test]
    fn device_id_is_fingerprint_prefix() {
        let mut fp = [0u8; 32];
        for (i, b) in fp.iter_mut().enumerate() {
            *b = u8::try_from(i).unwrap_or_default();
        }
        let id = Fingerprint(fp).device_id();
        assert_eq!(&id.0[..], &fp[..16]);
    }

    #[test]
    fn device_type_codes_round_trip() {
        for t in [
            DeviceType::Phone,
            DeviceType::Tablet,
            DeviceType::Desktop,
            DeviceType::Laptop,
            DeviceType::Unknown,
        ] {
            assert_eq!(DeviceType::from_code(&t.code().to_string()), t);
            assert_eq!(DeviceType::from(u8::from(t)), t);
        }
        assert_eq!(DeviceType::from(200), DeviceType::Unknown);
    }
}
