//! mDNS / DNS-SD via `mdns-sd` (runs its own thread; no polling here).

use std::collections::HashMap;
use std::net::IpAddr;
use std::sync::{Arc, Mutex, PoisonError};

use mdns_sd::{ServiceDaemon, ServiceEvent, ServiceInfo};
use tokio::sync::mpsc;
use zenfy_proto::{DeviceId, MDNS_SERVICE_TYPE};

use crate::{Announcement, DiscoveryError, DiscoveryEvent, Source, peer_from_txt, txt_for};

pub(crate) struct Mdns {
    daemon: ServiceDaemon,
    /// Registered service, if this device announces itself.
    fullname: Option<String>,
    own: DeviceId,
    tx: mpsc::Sender<DiscoveryEvent>,
    /// Instance full name to device ID, shared by successive browse tasks.
    by_name: Arc<Mutex<HashMap<String, DeviceId>>>,
    task: tokio::task::JoinHandle<()>,
}

#[allow(clippy::needless_pass_by_value)] // used with map_err
fn err(e: mdns_sd::Error) -> DiscoveryError {
    DiscoveryError::Mdns(e.to_string())
}

impl Mdns {
    pub(crate) fn start(
        own: DeviceId,
        ann: &Announcement,
        announce: bool,
        tx: mpsc::Sender<DiscoveryEvent>,
    ) -> Result<Self, DiscoveryError> {
        let daemon = ServiceDaemon::new().map_err(err)?;
        // Instance names must be unique on the link: use the device ID, and
        // carry the human name in TXT `n`.
        let instance = own.to_string();
        let host = format!("{instance}.local.");
        let info = ServiceInfo::new(
            MDNS_SERVICE_TYPE,
            &instance,
            &host,
            "",
            ann.port,
            &txt_for(own, ann)[..],
        )
        .map_err(err)?
        .enable_addr_auto();
        let fullname = if announce {
            let name = info.get_fullname().to_owned();
            daemon.register(info).map_err(err)?;
            Some(name)
        } else {
            None
        };
        let by_name = Arc::new(Mutex::new(HashMap::new()));
        let task = spawn_browse(&daemon, own, tx.clone(), by_name.clone())?;
        Ok(Self {
            daemon,
            fullname,
            own,
            tx,
            by_name,
            task,
        })
    }

    /// Browses again: sends a fresh query, so devices that appeared since
    /// (or whose announcements we missed) answer now.
    pub(crate) fn refresh(&mut self) -> Result<(), DiscoveryError> {
        // Browsing the same type again replaces the old subscription.
        let task = spawn_browse(
            &self.daemon,
            self.own,
            self.tx.clone(),
            self.by_name.clone(),
        )?;
        std::mem::replace(&mut self.task, task).abort();
        Ok(())
    }

    pub(crate) fn stop(self) {
        if let Some(name) = &self.fullname {
            let _ = self.daemon.unregister(name);
        }
        let _ = self.daemon.shutdown();
        self.task.abort();
    }
}

/// Starts browsing and forwards results until the subscription ends.
fn spawn_browse(
    daemon: &ServiceDaemon,
    own: DeviceId,
    tx: mpsc::Sender<DiscoveryEvent>,
    by_name: Arc<Mutex<HashMap<String, DeviceId>>>,
) -> Result<tokio::task::JoinHandle<()>, DiscoveryError> {
    let events = daemon.browse(MDNS_SERVICE_TYPE).map_err(err)?;
    Ok(tokio::spawn(async move {
        while let Ok(event) = events.recv_async().await {
            let out = match event {
                ServiceEvent::ServiceResolved(svc) => {
                    let props: HashMap<String, String> = svc
                        .txt_properties
                        .iter()
                        .map(|p| (p.key().to_owned(), p.val_str().to_owned()))
                        .collect();
                    let ips: Vec<IpAddr> = svc
                        .addresses
                        .iter()
                        .map(mdns_sd::ScopedIp::to_ip_addr)
                        .collect();
                    match peer_from_txt(&props, &ips, svc.port) {
                        Some(peer) if peer.id != own => {
                            by_name
                                .lock()
                                .unwrap_or_else(PoisonError::into_inner)
                                .insert(svc.fullname.clone(), peer.id);
                            Some(DiscoveryEvent::Found(peer))
                        }
                        _ => None,
                    }
                }
                ServiceEvent::ServiceRemoved(_, fullname) => {
                    let mut names = by_name.lock().unwrap_or_else(PoisonError::into_inner);
                    // A renamed device removes its old record after it
                    // announced the new one: it is only gone when no record
                    // for it is left.
                    names
                        .remove(&fullname)
                        .filter(|id| !names.values().any(|v| v == id))
                        .map(|id| DiscoveryEvent::Lost(id, Source::Mdns))
                }
                _ => None,
            };
            if let Some(ev) = out
                && tx.send(ev).await.is_err()
            {
                break;
            }
        }
    }))
}
