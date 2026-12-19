//! UDP multicast beacon fallback (PROTOCOL.md §3.2). Replies also go by unicast (ADR 0019).

use std::collections::HashMap;
use std::net::{Ipv4Addr, SocketAddr, SocketAddrV4};
use std::sync::Arc;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use socket2::{Domain, Protocol, Socket, Type};
use tokio::net::UdpSocket;
use tokio::sync::mpsc;
use zenfy_crypto::Identity;
use zenfy_proto::{BEACON_GROUP_V4, BEACON_PORT, DeviceId};

use crate::beacon::{self, Beacon, BeaconKind, MAX_BEACON_LEN};
use crate::{Announcement, DiscoveredPeer, DiscoveryError, DiscoveryEvent, Source};

/// After the start-up burst (0, 1, 3 and 7 s), every device keeps announcing
/// at this pace. A device that can't send multicast (a sideloaded iPhone,
/// ADR 0018) can't ask who is there, so it only learns about others from
/// their announcements; without a steady pace it saw nobody whose app wasn't
/// on screen (ADR 0021). One small packet every 10 s costs nothing.
const KEEPALIVE: Duration = Duration::from_secs(10);
const REPLY_COOLDOWN: Duration = Duration::from_secs(5);
/// A device found by beacon is dropped when nothing was heard from it for
/// this long: three keepalives missed. Devices that can't send multicast
/// can't say goodbye either, and an iPhone in the background stops answering.
const BEACON_SILENCE: Duration = Duration::from_secs(35);

fn now_secs() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| d.as_secs())
}

fn socket() -> std::io::Result<UdpSocket> {
    let s = Socket::new(Domain::IPV4, Type::DGRAM, Some(Protocol::UDP))?;
    s.set_reuse_address(true)?;
    #[cfg(all(unix, not(any(target_os = "solaris", target_os = "illumos"))))]
    s.set_reuse_port(true)?;
    s.set_nonblocking(true)?;
    s.bind(&SocketAddr::V4(SocketAddrV4::new(Ipv4Addr::UNSPECIFIED, BEACON_PORT)).into())?;
    s.join_multicast_v4(&BEACON_GROUP_V4, &Ipv4Addr::UNSPECIFIED)?;
    s.set_multicast_ttl_v4(1)?;
    s.set_multicast_loop_v4(true)?;
    UdpSocket::from_std(s.into())
}

pub(crate) struct BeaconService {
    task: tokio::task::JoinHandle<()>,
    goodbye: Option<(Arc<UdpSocket>, Vec<u8>)>,
    refresh: Arc<tokio::sync::Notify>,
}

impl BeaconService {
    pub(crate) fn start(
        identity: Arc<Identity>,
        ann: &Announcement,
        tx: mpsc::Sender<DiscoveryEvent>,
    ) -> Result<Self, DiscoveryError> {
        let sock = Arc::new(socket()?);
        let own = identity.device_id();
        let make = |kind| {
            let b = Beacon {
                id: own,
                name: ann.name.clone(),
                dtype: ann.dtype,
                port: ann.port,
                pubkey: identity.public_key(),
                ts: now_secs(),
            };
            beacon::encode(&identity, kind, &b).ok()
        };
        let goodbye = make(BeaconKind::Goodbye).map(|p| (sock.clone(), p));
        let template = Beacon {
            id: own,
            name: ann.name.clone(),
            dtype: ann.dtype,
            port: ann.port,
            pubkey: identity.public_key(),
            ts: 0,
        };
        let refresh = Arc::new(tokio::sync::Notify::new());
        let task = tokio::spawn(run(sock, identity, template, own, tx, refresh.clone()));
        Ok(Self {
            task,
            goodbye,
            refresh,
        })
    }

    /// Announces once now; peers that hear it reply (after their cooldown).
    pub(crate) fn refresh(&self) {
        self.refresh.notify_one();
    }

    pub(crate) fn stop(self) {
        if let Some((sock, pkt)) = self.goodbye {
            let dest = SocketAddr::V4(SocketAddrV4::new(BEACON_GROUP_V4, BEACON_PORT));
            let _ = sock.try_send_to(&pkt, dest);
        }
        self.task.abort();
    }
}

async fn run(
    sock: Arc<UdpSocket>,
    identity: Arc<Identity>,
    template: Beacon,
    own: DeviceId,
    tx: mpsc::Sender<DiscoveryEvent>,
    refresh: Arc<tokio::sync::Notify>,
) {
    let dest = SocketAddr::V4(SocketAddrV4::new(BEACON_GROUP_V4, BEACON_PORT));
    let announce = |template: &Beacon| {
        let mut b = template.clone();
        b.ts = now_secs();
        beacon::encode(&identity, BeaconKind::Announce, &b).ok()
    };
    let mut interval = Duration::from_secs(1);
    // Announce at 0, 1, 3 and 7 s, then every KEEPALIVE.
    let mut next = tokio::time::Instant::now();
    let mut last_reply: HashMap<DeviceId, Instant> = HashMap::new();
    let mut last_heard: HashMap<DeviceId, Instant> = HashMap::new();
    let mut buf = vec![0u8; MAX_BEACON_LEN + 1];
    loop {
        // Both a tick and a refresh announce, then drop who went silent.
        let announce_now = tokio::select! {
            () = tokio::time::sleep_until(next) => {
                next = tokio::time::Instant::now() + interval;
                interval = (interval * 2).min(KEEPALIVE);
                true
            }
            () = refresh.notified() => true,
            recv = sock.recv_from(&mut buf) => {
                let Ok((n, from)) = recv else { continue };
                let Ok((kind, b)) = beacon::decode(&buf[..n], now_secs()) else { continue };
                if b.id == own {
                    continue;
                }
                let event = match kind {
                    BeaconKind::Goodbye => {
                        last_heard.remove(&b.id);
                        DiscoveryEvent::Lost(b.id, Source::Beacon)
                    }
                    BeaconKind::Announce => {
                        last_heard.insert(b.id, Instant::now());
                        // Reply so the sender sees us without waiting for our
                        // next keepalive. Also reply straight to the sender: a
                        // device that can't send multicast (an iPhone without
                        // Apple's multicast entitlement, ADR 0018) is then
                        // still seen by everyone whose beacons it hears, and a
                        // firewall lets the reply in as an answer to the
                        // sender's own multicast.
                        let now = Instant::now();
                        if last_reply.get(&b.id).is_none_or(|t| now.duration_since(*t) > REPLY_COOLDOWN) {
                            last_reply.insert(b.id, now);
                            if let Some(pkt) = announce(&template) {
                                let _ = sock.send_to(&pkt, dest).await;
                                let _ = sock.send_to(&pkt, from).await;
                            }
                        }
                        DiscoveryEvent::Found(DiscoveredPeer {
                            id: b.id,
                            name: b.name,
                            dtype: b.dtype,
                            addrs: vec![SocketAddr::new(from.ip(), b.port)],
                            source: Source::Beacon,
                        })
                    }
                };
                if tx.send(event).await.is_err() {
                    return;
                }
                false
            }
        };
        if !announce_now {
            continue;
        }
        if let Some(pkt) = announce(&template) {
            let _ = sock.send_to(&pkt, dest).await;
        }
        let now = Instant::now();
        let silent: Vec<DeviceId> = last_heard
            .iter()
            .filter(|(_, t)| now.duration_since(**t) > BEACON_SILENCE)
            .map(|(id, _)| *id)
            .collect();
        for id in silent {
            last_heard.remove(&id);
            last_reply.remove(&id);
            if tx
                .send(DiscoveryEvent::Lost(id, Source::Beacon))
                .await
                .is_err()
            {
                return;
            }
        }
    }
}
