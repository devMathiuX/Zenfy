//! Devices seen on the network, merged from mDNS and the beacon.
//!
//! The two discovery sources report the same device separately, each with
//! its own addresses. Keeping only the latest report made a device flip
//! between two address lists (and jump around the UI, which saw it "found"
//! again each time), and one source losing it hid it even while the other
//! still saw it. This table keeps one sighting per source and shows the
//! merge.

use std::collections::HashMap;
use std::net::SocketAddr;

use zenfy_discovery::{DiscoveredPeer, Source};
use zenfy_proto::DeviceId;

#[derive(Debug, Default)]
struct Entry {
    mdns: Option<DiscoveredPeer>,
    beacon: Option<DiscoveredPeer>,
    /// The source that reported last: its name and type win.
    latest: Option<Source>,
    /// The address the last successful connection used.
    worked: Option<SocketAddr>,
}

impl Entry {
    fn slot(&mut self, source: Source) -> &mut Option<DiscoveredPeer> {
        match source {
            Source::Mdns => &mut self.mdns,
            Source::Beacon => &mut self.beacon,
        }
    }

    fn merged(&self) -> Option<DiscoveredPeer> {
        let newest = match self.latest {
            Some(Source::Beacon) => self.beacon.as_ref().or(self.mdns.as_ref()),
            _ => self.mdns.as_ref().or(self.beacon.as_ref()),
        }?;
        // The address that worked first; then the beacon's, which is the
        // address its packets came from and so is reachable; then mDNS's
        // (IPv4 first). Duplicates dropped.
        let mut addrs: Vec<SocketAddr> = Vec::new();
        let candidates = self
            .worked
            .iter()
            .chain(self.beacon.iter().flat_map(|p| p.addrs.iter()))
            .chain(self.mdns.iter().flat_map(|p| p.addrs.iter()));
        for a in candidates {
            if !addrs.contains(a) {
                addrs.push(*a);
            }
        }
        Some(DiscoveredPeer {
            id: newest.id,
            name: newest.name.clone(),
            dtype: newest.dtype,
            addrs,
            // Stable, so reports from the other source don't count as a change.
            source: if self.beacon.is_some() {
                Source::Beacon
            } else {
                Source::Mdns
            },
        })
    }
}

/// What a change did to the merged view.
#[derive(Debug, PartialEq, Eq)]
pub(crate) enum Change {
    /// Nothing the UI shows changed.
    None,
    /// The device is new, or its name, type or addresses changed.
    Found(DiscoveredPeer),
    /// The device is gone.
    Lost(DeviceId),
}

/// Devices seen on the network.
#[derive(Debug, Default)]
pub(crate) struct PeerTable {
    entries: HashMap<DeviceId, Entry>,
}

impl PeerTable {
    /// Records a sighting from one source.
    pub(crate) fn found(&mut self, p: DiscoveredPeer) -> Change {
        let id = p.id;
        let entry = self.entries.entry(id).or_default();
        let before = entry.merged();
        let source = p.source;
        entry.latest = Some(source);
        *entry.slot(source) = Some(p);
        let after = entry.merged();
        match after {
            Some(a) if before.as_ref() != Some(&a) => Change::Found(a),
            _ => Change::None,
        }
    }

    /// One source stopped seeing a device.
    ///
    /// The beacon is two-way (others answer it), so when it loses a device
    /// the device is gone, even if a stale mDNS record (kept for up to an
    /// hour by some stacks) still names it. When mDNS loses a device, the
    /// beacon may still see it. A device that can't send multicast (an
    /// iPhone without Apple's entitlement) is never seen by the beacon, so
    /// mDNS alone decides for it.
    pub(crate) fn lost(&mut self, id: DeviceId, source: Source) -> Change {
        let Some(entry) = self.entries.get_mut(&id) else {
            return Change::None;
        };
        let gone = match source {
            Source::Beacon => true,
            Source::Mdns => {
                entry.mdns = None;
                entry.beacon.is_none()
            }
        };
        if gone {
            self.entries.remove(&id);
            return Change::Lost(id);
        }
        entry.latest = Some(Source::Beacon);
        // The addresses may have changed; the UI keeps the device in place.
        entry.merged().map_or(Change::None, Change::Found)
    }

    /// Remembers the address a connection to `id` used, to try it first next time.
    pub(crate) fn worked(&mut self, id: DeviceId, addr: SocketAddr) {
        if let Some(e) = self.entries.get_mut(&id) {
            e.worked = Some(addr);
        }
    }

    pub(crate) fn get(&self, id: &DeviceId) -> Option<DiscoveredPeer> {
        self.entries.get(id).and_then(Entry::merged)
    }

    pub(crate) fn all(&self) -> Vec<DiscoveredPeer> {
        self.entries.values().filter_map(Entry::merged).collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use zenfy_proto::DeviceType;

    fn id() -> DeviceId {
        zenfy_crypto::Identity::generate()
            .expect("identity")
            .device_id()
    }

    fn sighting(id: DeviceId, source: Source, name: &str, addrs: &[&str]) -> DiscoveredPeer {
        DiscoveredPeer {
            id,
            name: name.into(),
            dtype: DeviceType::Phone,
            addrs: addrs.iter().map(|a| a.parse().expect("addr")).collect(),
            source,
        }
    }

    #[test]
    fn two_sources_do_not_flip_flop() {
        let id = id();
        let mut t = PeerTable::default();
        let m = sighting(
            id,
            Source::Mdns,
            "Phone",
            &["10.0.0.5:4000", "169.254.1.1:4000"],
        );
        let b = sighting(id, Source::Beacon, "Phone", &["192.168.1.5:4000"]);
        assert!(matches!(t.found(m.clone()), Change::Found(_)));
        let Change::Found(p) = t.found(b.clone()) else {
            panic!("beacon adds an address")
        };
        assert_eq!(p.addrs[0], "192.168.1.5:4000".parse().expect("addr"));
        assert_eq!(p.addrs.len(), 3);
        // The same reports again change nothing the UI sees.
        assert_eq!(t.found(m), Change::None);
        assert_eq!(t.found(b), Change::None);
    }

    #[test]
    fn mdns_loss_keeps_a_beacon_peer() {
        let id = id();
        let mut t = PeerTable::default();
        t.found(sighting(id, Source::Mdns, "Phone", &["10.0.0.5:4000"]));
        t.found(sighting(id, Source::Beacon, "Phone", &["10.0.0.5:4000"]));
        assert!(!matches!(t.lost(id, Source::Mdns), Change::Lost(_)));
        assert!(t.get(&id).is_some());
        assert_eq!(t.lost(id, Source::Beacon), Change::Lost(id));
        assert!(t.get(&id).is_none());
    }

    #[test]
    fn beacon_loss_removes_a_stale_mdns_record() {
        let id = id();
        let mut t = PeerTable::default();
        t.found(sighting(id, Source::Mdns, "PC", &["10.0.0.5:4000"]));
        t.found(sighting(id, Source::Beacon, "PC", &["10.0.0.5:4000"]));
        assert_eq!(t.lost(id, Source::Beacon), Change::Lost(id));
    }

    #[test]
    fn rename_is_one_found() {
        let id = id();
        let mut t = PeerTable::default();
        t.found(sighting(id, Source::Beacon, "Old", &["10.0.0.5:4000"]));
        let Change::Found(p) = t.found(sighting(id, Source::Beacon, "New", &["10.0.0.5:4000"]))
        else {
            panic!("rename shows")
        };
        assert_eq!(p.name, "New");
    }

    #[test]
    fn address_that_worked_goes_first() {
        let id = id();
        let mut t = PeerTable::default();
        t.found(sighting(
            id,
            Source::Mdns,
            "PC",
            &["10.0.0.5:4000", "10.0.0.6:4000"],
        ));
        t.worked(id, "10.0.0.6:4000".parse().expect("addr"));
        let p = t.get(&id).expect("peer");
        assert_eq!(
            p.addrs,
            vec![
                "10.0.0.6:4000".parse::<SocketAddr>().expect("addr"),
                "10.0.0.5:4000".parse().expect("addr"),
            ]
        );
    }
}
