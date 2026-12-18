//! Peer discovery: mDNS/DNS-SD, the multicast beacon fallback, and manual peers.
//!
//! Discovery only produces hints (address, port, claimed identity). Peers are
//! authenticated later by the TLS handshake and `Hello` exchange.

#![forbid(unsafe_code)]

pub mod beacon;
mod mdns;
mod multicast;

use std::collections::HashMap;
use std::net::{IpAddr, SocketAddr};
use std::sync::Arc;

use tokio::sync::mpsc;
use zenfy_crypto::Identity;
use zenfy_proto::{DeviceId, DeviceType};

/// How a peer was found.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Source {
    /// mDNS / DNS-SD.
    Mdns,
    /// Multicast beacon fallback.
    Beacon,
}

/// A peer seen on the network.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DiscoveredPeer {
    /// Claimed device ID (verified only when connecting).
    pub id: DeviceId,
    /// Claimed name.
    pub name: String,
    /// Device type.
    pub dtype: DeviceType,
    /// Addresses to try, IPv4 first.
    pub addrs: Vec<SocketAddr>,
    /// Source of this sighting.
    pub source: Source,
}

/// Discovery events.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum DiscoveryEvent {
    /// A peer appeared or its details changed.
    Found(DiscoveredPeer),
    /// A peer said goodbye or its record expired, as seen by one source.
    /// The other source may still see it.
    Lost(DeviceId, Source),
}

/// What this device announces.
#[derive(Debug, Clone)]
pub struct Announcement {
    /// Device name.
    pub name: String,
    /// Device type.
    pub dtype: DeviceType,
    /// QUIC port.
    pub port: u16,
}

/// Discovery settings.
#[derive(Debug, Clone)]
pub struct Options {
    /// Use mDNS.
    pub mdns: bool,
    /// Register this device's service with `mdns-sd`. Off where the OS
    /// announces it instead (iOS publishes through Bonjour, ADR 0018);
    /// browsing still runs.
    pub mdns_announce: bool,
    /// Use the multicast beacon fallback.
    pub beacon: bool,
}

impl Default for Options {
    fn default() -> Self {
        Self {
            mdns: true,
            mdns_announce: true,
            beacon: true,
        }
    }
}

/// Errors starting discovery.
#[derive(Debug, thiserror::Error)]
pub enum DiscoveryError {
    /// The mDNS daemon failed.
    #[error("mDNS: {0}")]
    Mdns(String),
    /// Socket error.
    #[error("I/O: {0}")]
    Io(#[from] std::io::Error),
}

/// A running discovery service. Dropping it stops announcing.
pub struct Discovery {
    mdns: Option<mdns::Mdns>,
    beacon: Option<multicast::BeaconService>,
}

impl core::fmt::Debug for Discovery {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        f.debug_struct("Discovery")
            .field("mdns", &self.mdns.is_some())
            .field("beacon", &self.beacon.is_some())
            .finish()
    }
}

impl Discovery {
    /// Starts announcing and browsing. Events arrive on the returned channel.
    ///
    /// mDNS and the beacon each fail independently: if one cannot start, the
    /// other still runs. An error is returned only if neither starts.
    ///
    /// # Errors
    /// Fails if no discovery mechanism could start.
    pub fn start(
        identity: Arc<Identity>,
        ann: &Announcement,
        opts: &Options,
    ) -> Result<(Self, mpsc::Receiver<DiscoveryEvent>), DiscoveryError> {
        let (tx, rx) = mpsc::channel(64);
        let own = identity.device_id();
        let mut first_err = None;
        let mdns = if opts.mdns {
            match mdns::Mdns::start(own, ann, opts.mdns_announce, tx.clone()) {
                Ok(m) => Some(m),
                Err(e) => {
                    tracing::warn!("mDNS unavailable: {e}");
                    first_err = Some(e);
                    None
                }
            }
        } else {
            None
        };
        let beacon = if opts.beacon {
            match multicast::BeaconService::start(identity, ann, tx) {
                Ok(b) => Some(b),
                Err(e) => {
                    tracing::warn!("beacon unavailable: {e}");
                    first_err.get_or_insert(e);
                    None
                }
            }
        } else {
            None
        };
        if mdns.is_none()
            && beacon.is_none()
            && let Some(e) = first_err
        {
            return Err(e);
        }
        Ok((Self { mdns, beacon }, rx))
    }

    /// Asks the network again who is there: a new mDNS query and one beacon
    /// announcement. Call it when the user is looking at the device list,
    /// so devices that appeared since show up without a restart.
    pub fn refresh(&mut self) {
        if let Some(m) = self.mdns.as_mut()
            && let Err(e) = m.refresh()
        {
            tracing::warn!("mDNS refresh failed: {e}");
        }
        if let Some(b) = &self.beacon {
            b.refresh();
        }
    }

    /// Stops announcing (mDNS unregister and a beacon goodbye).
    pub fn stop(&mut self) {
        if let Some(m) = self.mdns.take() {
            m.stop();
        }
        if let Some(b) = self.beacon.take() {
            b.stop();
        }
    }
}

impl Drop for Discovery {
    fn drop(&mut self) {
        self.stop();
    }
}

/// Parses mDNS TXT properties into a peer (PROTOCOL.md §3.1).
///
/// Returns `None` for other protocol versions or malformed records.
#[must_use]
pub fn peer_from_txt<S: std::hash::BuildHasher>(
    props: &HashMap<String, String, S>,
    ips: &[IpAddr],
    srv_port: u16,
) -> Option<DiscoveredPeer> {
    let version: u16 = props.get("v")?.parse().ok()?;
    if version != zenfy_proto::PROTOCOL_VERSION.0 {
        return None;
    }
    let id: DeviceId = props.get("id")?.parse().ok()?;
    let name = props.get("n").cloned().unwrap_or_default();
    if name.len() > zenfy_proto::MAX_DEVICE_NAME_LEN || name.chars().any(char::is_control) {
        return None;
    }
    let dtype = DeviceType::from_code(props.get("t").map_or("u", String::as_str));
    let port = if srv_port == 0 {
        props.get("p")?.parse().ok()?
    } else {
        srv_port
    };
    let mut ips = ips.to_vec();
    ips.sort_by_key(IpAddr::is_ipv6);
    let addrs = ips
        .into_iter()
        .map(|ip| SocketAddr::new(ip, port))
        .collect();
    Some(DiscoveredPeer {
        id,
        name,
        dtype,
        addrs,
        source: Source::Mdns,
    })
}

/// TXT properties this device announces.
#[must_use]
pub fn txt_for(own: DeviceId, ann: &Announcement) -> Vec<(String, String)> {
    vec![
        ("v".into(), zenfy_proto::PROTOCOL_VERSION.0.to_string()),
        ("id".into(), own.to_string()),
        ("n".into(), ann.name.clone()),
        ("t".into(), ann.dtype.code().to_string()),
        ("p".into(), ann.port.to_string()),
    ]
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn txt_round_trips() {
        let own = DeviceId([5; 16]);
        let ann = Announcement {
            name: "Quiet Maple".into(),
            dtype: DeviceType::Desktop,
            port: 4000,
        };
        let props: HashMap<_, _> = txt_for(own, &ann).into_iter().collect();
        let ips = [
            "fe80::1".parse().expect("ip"),
            "192.168.1.9".parse().expect("ip"),
        ];
        let p = peer_from_txt(&props, &ips, 0).expect("peer");
        assert_eq!(p.id, own);
        assert_eq!(p.name, "Quiet Maple");
        assert_eq!(p.dtype, DeviceType::Desktop);
        assert_eq!(p.addrs[0], "192.168.1.9:4000".parse().expect("addr"));
    }

    #[test]
    fn other_versions_are_ignored() {
        let mut props: HashMap<_, _> = txt_for(
            DeviceId([1; 16]),
            &Announcement {
                name: "x".into(),
                dtype: DeviceType::Phone,
                port: 1,
            },
        )
        .into_iter()
        .collect();
        props.insert("v".into(), "2".into());
        assert!(peer_from_txt(&props, &[], 1).is_none());
    }
}
