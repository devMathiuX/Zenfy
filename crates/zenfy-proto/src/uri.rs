//! QR pairing URI: `zenfy://<host>:<port>/<device-id>/<fingerprint>` (PROTOCOL.md §3.3).

use core::fmt;
use core::net::{IpAddr, SocketAddr};
use core::str::FromStr;

use crate::{DeviceId, Fingerprint};

/// Parsed QR pairing URI.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PairingUri {
    /// Address of the device's QUIC endpoint.
    pub addr: SocketAddr,
    /// Device ID.
    pub id: DeviceId,
    /// Fingerprint to pin.
    pub fingerprint: Fingerprint,
}

/// Error parsing a [`PairingUri`].
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum UriError {
    /// Not a `zenfy://` URI or has the wrong number of parts.
    #[error("not a zenfy pairing URI")]
    Format,
    /// The address is not `ip:port`.
    #[error("invalid address")]
    Addr,
    /// The device ID or fingerprint is invalid.
    #[error("invalid identity")]
    Identity,
    /// The device ID is not derived from the fingerprint.
    #[error("device ID does not match fingerprint")]
    Mismatch,
}

impl FromStr for PairingUri {
    type Err = UriError;
    fn from_str(s: &str) -> Result<Self, Self::Err> {
        if s.len() > 256 {
            return Err(UriError::Format);
        }
        let rest = s.strip_prefix("zenfy://").ok_or(UriError::Format)?;
        let mut parts = rest.split('/');
        let (Some(addr), Some(id), Some(fp), None) =
            (parts.next(), parts.next(), parts.next(), parts.next())
        else {
            return Err(UriError::Format);
        };
        let addr: SocketAddr = addr.parse().map_err(|_| UriError::Addr)?;
        let id: DeviceId = id.parse().map_err(|_| UriError::Identity)?;
        let fingerprint: Fingerprint = fp.parse().map_err(|_| UriError::Identity)?;
        if fingerprint.device_id() != id {
            return Err(UriError::Mismatch);
        }
        Ok(Self {
            addr,
            id,
            fingerprint,
        })
    }
}

impl fmt::Display for PairingUri {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let host = match self.addr.ip() {
            IpAddr::V4(ip) => ip.to_string(),
            IpAddr::V6(ip) => format!("[{ip}]"),
        };
        write!(
            f,
            "zenfy://{host}:{}/{}/{}",
            self.addr.port(),
            self.id,
            self.fingerprint
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use proptest::prelude::*;

    fn sample(addr: &str) -> PairingUri {
        let fingerprint = Fingerprint([9; 32]);
        PairingUri {
            addr: addr.parse().expect("addr"),
            id: fingerprint.device_id(),
            fingerprint,
        }
    }

    #[test]
    fn round_trips_v4_and_v6() {
        for a in ["192.168.1.20:52790", "[fe80::1]:4000"] {
            let u = sample(a);
            assert_eq!(u.to_string().parse::<PairingUri>(), Ok(u));
        }
    }

    #[test]
    fn rejects_mismatched_identity() {
        let u = sample("10.0.0.1:1");
        let other = DeviceId([1; 16]);
        let s = format!("zenfy://10.0.0.1:1/{other}/{}", u.fingerprint);
        assert_eq!(s.parse::<PairingUri>(), Err(UriError::Mismatch));
    }

    #[test]
    fn rejects_garbage() {
        for s in [
            "http://x",
            "zenfy://",
            "zenfy://1.2.3.4:5/a/b/c",
            "zenfy://host:1/a/b",
        ] {
            assert!(s.parse::<PairingUri>().is_err(), "{s}");
        }
    }

    proptest! {
        #[test]
        fn parser_never_panics(s in "zenfy://\\PC{0,120}") {
            let _ = s.parse::<PairingUri>();
        }
    }
}
