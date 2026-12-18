//! The `Node`: one running Zenfy device.

use std::collections::{HashMap, HashSet};
use std::net::{IpAddr, Ipv4Addr, Ipv6Addr, SocketAddr};
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;
use std::time::{SystemTime, UNIX_EPOCH};

use tokio::sync::{mpsc, oneshot};
use zenfy_crypto::{Identity, PairingCode};
use zenfy_discovery::{Announcement, DiscoveredPeer, Discovery, DiscoveryEvent};
use zenfy_proto::{
    DEFAULT_QUIC_PORT, DeviceId, DeviceType, Fingerprint, PairingUri, cancel_reason,
};
use zenfy_transfer::{
    Canceller, Delegate, Endpoint, IncomingItem, LocalInfo, OfferDecision, PeerConnection,
    PeerDecision, PeerInfo, ReceiveOptions, Role, SendItem, SendOptions, SessionEvent,
    SessionOutcome, Tuning,
};

use crate::history::{self, Direction, HistoryEntry, HistoryItem};
use crate::names::{Lang, default_name};
use crate::peers::{Change, PeerTable};
use crate::store::{self, TrustState, TrustStore};

/// Identifies one send or receive session within this node.
pub type SessionId = u64;

/// Node configuration.
#[derive(Debug, Clone)]
#[allow(clippy::struct_excessive_bools)] // independent switches, not states
pub struct Config {
    /// Where the identity, settings and trust store live.
    pub data_dir: PathBuf,
    /// Where received files are saved.
    pub download_dir: PathBuf,
    /// Device name override (otherwise saved setting, otherwise generated).
    pub device_name: Option<String>,
    /// Device type to announce.
    pub dtype: DeviceType,
    /// QUIC port; `None` tries the default and falls back to an ephemeral port.
    pub port: Option<u16>,
    /// Address to bind (unspecified IPv6 = dual-stack where possible).
    pub bind_ip: IpAddr,
    /// Announce and browse on the LAN.
    pub discovery: bool,
    /// Announce this device over mDNS from the core. Off on iOS, where the
    /// app announces through Bonjour instead (ADR 0018).
    pub mdns_announce: bool,
    /// Run pairing when sending to a device we have never verified.
    pub verify_new_peers: bool,
    /// Accept offers from trusted devices marked auto-accept without asking.
    pub auto_accept_trusted: bool,
    /// How long to wait for the local user to answer an offer or code.
    pub decision_timeout: Duration,
    /// Language for the generated device name.
    pub lang: Lang,
    /// Data streams in flight per session.
    pub parallel: usize,
    /// QUIC tuning.
    pub tuning: Tuning,
}

impl Config {
    /// Defaults for the given directories.
    #[must_use]
    pub fn new(data_dir: PathBuf, download_dir: PathBuf) -> Self {
        Self {
            data_dir,
            download_dir,
            device_name: None,
            dtype: DeviceType::Desktop,
            port: None,
            bind_ip: IpAddr::V6(Ipv6Addr::UNSPECIFIED),
            discovery: true,
            mdns_announce: true,
            verify_new_peers: true,
            auto_accept_trusted: false,
            decision_timeout: Duration::from_secs(120),
            lang: Lang::En,
            parallel: zenfy_transfer::DEFAULT_PARALLEL_STREAMS,
            tuning: Tuning::default(),
        }
    }
}

/// Where to send.
#[derive(Debug, Clone, Copy)]
pub enum Target {
    /// A discovered device.
    Peer(DeviceId),
    /// An address typed by the user.
    Addr(SocketAddr),
    /// A scanned QR code (pins the fingerprint, skips the code comparison).
    Uri(PairingUri),
}

/// Everything the app needs to show.
#[derive(Debug, Clone)]
pub enum Event {
    /// A device appeared on the network.
    PeerFound(DiscoveredPeer),
    /// A device left.
    PeerLost(DeviceId),
    /// Show this code; answer with [`Node::confirm_pairing`].
    PairingCode {
        /// Session.
        session: SessionId,
        /// The other device.
        peer: PeerInfo,
        /// Code to compare.
        code: PairingCode,
    },
    /// A known device presented a different key. The transfer is blocked
    /// until the codes are compared again.
    FingerprintChanged {
        /// Session.
        session: SessionId,
        /// The device.
        peer: PeerInfo,
    },
    /// The device is now trusted.
    Paired {
        /// The device.
        peer: PeerInfo,
    },
    /// Answer with [`Node::accept`] or [`Node::decline`].
    IncomingOffer {
        /// Session.
        session: SessionId,
        /// Sender.
        peer: PeerInfo,
        /// Items (with sanitization result).
        items: Vec<IncomingItem>,
        /// Whether the sender is a trusted (verified) device.
        verified: bool,
    },
    /// Per-item progress.
    Progress {
        /// Session.
        session: SessionId,
        /// Item.
        item_id: u32,
        /// Bytes done.
        done: u64,
        /// Item size.
        total: u64,
    },
    /// An item completed.
    ItemCompleted {
        /// Session.
        session: SessionId,
        /// Item.
        item_id: u32,
        /// Saved path (receiver).
        path: Option<PathBuf>,
    },
    /// An item failed.
    ItemFailed {
        /// Session.
        session: SessionId,
        /// Item.
        item_id: u32,
        /// A `cancel_reason` code.
        reason: u16,
    },
    /// Text arrived.
    TextReceived {
        /// Session.
        session: SessionId,
        /// The text.
        text: String,
    },
    /// A session started.
    SessionStarted {
        /// Session.
        session: SessionId,
        /// Our role.
        role: Role,
    },
    /// A session finished.
    SessionDone {
        /// Session.
        session: SessionId,
        /// Our role.
        role: Role,
        /// Result.
        outcome: SessionOutcome,
    },
    /// A session ended with an error.
    SessionFailed {
        /// Session.
        session: SessionId,
        /// Our role.
        role: Role,
        /// Human-readable reason (English; the UI maps `kind`).
        error: String,
        /// Machine-readable kind.
        kind: FailureKind,
    },
}

/// Why a session failed, for UI messages.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FailureKind {
    /// The receiver declined.
    Declined,
    /// Someone cancelled.
    Cancelled,
    /// Codes did not match or a user rejected them.
    PairingFailed,
    /// Could not reach the device.
    Unreachable,
    /// The device's identity did not match what we expected.
    IdentityMismatch,
    /// The device runs an incompatible version.
    Incompatible,
    /// Anything else.
    Other,
}

/// Node errors.
#[derive(Debug, thiserror::Error)]
pub enum NodeError {
    /// File or socket I/O.
    #[error("I/O error: {0}")]
    Io(#[from] std::io::Error),
    /// Endpoint setup failed.
    #[error("network setup failed: {0}")]
    Transfer(#[from] zenfy_transfer::TransferError),
    /// The target device is not known.
    #[error("unknown device")]
    UnknownPeer,
    /// No session with that ID is waiting for an answer.
    #[error("no pending decision for that session")]
    NoPending,
    /// A setting or argument was rejected.
    #[error("invalid {0}")]
    InvalidSetting(&'static str),
}

enum OfferAnswer {
    All,
    Only(Vec<u32>),
    Decline,
}

enum Pending {
    Code(oneshot::Sender<bool>),
    Offer(oneshot::Sender<OfferAnswer>),
}

struct Inner {
    identity: Arc<Identity>,
    local: Mutex<LocalInfo>,
    download_dir: Mutex<PathBuf>,
    auto_accept: AtomicBool,
    /// Per-session bookkeeping for the history.
    records: Mutex<HashMap<SessionId, Record>>,
    config: Config,
    endpoint: Endpoint,
    port: u16,
    trust: Mutex<TrustStore>,
    peers: Mutex<PeerTable>,
    pending: Mutex<HashMap<SessionId, Pending>>,
    cancels: Mutex<HashMap<SessionId, Canceller>>,
    receiving_from: Mutex<HashSet<DeviceId>>,
    discovery: Mutex<Option<Discovery>>,
    next: AtomicU64,
    events: mpsc::UnboundedSender<Event>,
}

/// What a running session will write to the history when it ends.
#[derive(Default)]
struct Record {
    peer_id: Option<DeviceId>,
    peer_name: String,
    items: Vec<HistoryItem>,
    roots: Vec<PathBuf>,
}

fn lock<T>(m: &Mutex<T>) -> std::sync::MutexGuard<'_, T> {
    m.lock().unwrap_or_else(std::sync::PoisonError::into_inner)
}

/// A running Zenfy device. Cheap to clone.
#[derive(Clone)]
pub struct Node {
    inner: Arc<Inner>,
}

impl core::fmt::Debug for Node {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        f.debug_struct("Node")
            .field("id", &self.device_id())
            .field("port", &self.inner.port)
            .finish_non_exhaustive()
    }
}

impl Node {
    /// Starts the node: loads or creates the identity, binds QUIC, starts
    /// discovery and the receive loop. Receive mode is always on.
    ///
    /// # Errors
    /// Fails if the data directory or the network endpoint cannot be set up.
    pub fn start(config: Config) -> Result<(Self, mpsc::UnboundedReceiver<Event>), NodeError> {
        std::fs::create_dir_all(&config.data_dir)?;
        std::fs::create_dir_all(&config.download_dir)?;
        let identity = Arc::new(store::load_or_create_identity(&config.data_dir)?);
        let settings = store::load_settings(&config.data_dir);
        let name = config
            .device_name
            .clone()
            .or(settings.device_name)
            .unwrap_or_else(|| default_name(identity.device_id(), config.lang));
        let local = LocalInfo {
            fingerprint: identity.fingerprint(),
            name: name.clone(),
            dtype: config.dtype,
        };

        let endpoint = bind(&identity, &config)?;
        let port = endpoint.local_addr()?.port();
        let (tx, rx) = mpsc::unbounded_channel();
        let trust = TrustStore::open(&config.data_dir);
        let inner = Arc::new(Inner {
            identity: identity.clone(),
            local: Mutex::new(local),
            download_dir: Mutex::new(config.download_dir.clone()),
            auto_accept: AtomicBool::new(config.auto_accept_trusted),
            records: Mutex::new(HashMap::new()),
            endpoint,
            port,
            trust: Mutex::new(trust),
            peers: Mutex::new(PeerTable::default()),
            pending: Mutex::new(HashMap::new()),
            cancels: Mutex::new(HashMap::new()),
            receiving_from: Mutex::new(HashSet::new()),
            discovery: Mutex::new(None),
            next: AtomicU64::new(1),
            events: tx,
            config,
        });
        let node = Self { inner };
        node.start_discovery(name);
        tokio::spawn(accept_loop(node.clone()));
        tokio::spawn(nudge_loop(Arc::downgrade(&node.inner)));
        Ok((node, rx))
    }

    /// This device's ID.
    #[must_use]
    pub fn device_id(&self) -> DeviceId {
        self.inner.identity.device_id()
    }

    /// This device's fingerprint.
    #[must_use]
    pub fn fingerprint(&self) -> Fingerprint {
        self.inner.identity.fingerprint()
    }

    /// This device's name.
    #[must_use]
    pub fn name(&self) -> String {
        lock(&self.inner.local).name.clone()
    }

    /// Looks for devices again (a fresh mDNS query and a beacon). Cheap; the
    /// app calls it while the device list is on screen.
    pub fn refresh_discovery(&self) {
        if let Some(d) = lock(&self.inner.discovery).as_mut() {
            d.refresh();
        }
    }

    /// The DNS-SD TXT properties this device announces (PROTOCOL.md §3.1).
    ///
    /// For platforms that advertise through the OS instead of `mdns-sd`,
    /// such as iOS through Bonjour (ADR 0018).
    #[must_use]
    pub fn mdns_txt(&self) -> Vec<(String, String)> {
        zenfy_discovery::txt_for(
            self.device_id(),
            &Announcement {
                name: self.name(),
                dtype: self.inner.config.dtype,
                port: self.inner.port,
            },
        )
    }

    /// Renames this device: saved to settings and announced again on the LAN.
    ///
    /// # Errors
    /// Fails if the name is empty, longer than 64 bytes or has control
    /// characters, or settings can't be saved.
    pub fn set_name(&self, name: &str) -> Result<(), NodeError> {
        let name = name.trim();
        if name.is_empty() || name.len() > 64 || name.chars().any(char::is_control) {
            return Err(NodeError::InvalidSetting("device name"));
        }
        name.clone_into(&mut lock(&self.inner.local).name);
        self.update_settings(|s| s.device_name = Some(name.to_owned()))?;
        if let Some(mut d) = lock(&self.inner.discovery).take() {
            d.stop();
        }
        self.start_discovery(name.to_owned());
        Ok(())
    }

    /// Where received files go.
    #[must_use]
    pub fn download_dir(&self) -> PathBuf {
        lock(&self.inner.download_dir).clone()
    }

    /// Changes where received files go (from the next transfer on) and saves it.
    ///
    /// # Errors
    /// Fails if the folder can't be created or settings can't be saved.
    pub fn set_download_dir(&self, dir: PathBuf) -> Result<(), NodeError> {
        std::fs::create_dir_all(&dir)?;
        lock(&self.inner.download_dir).clone_from(&dir);
        self.update_settings(|s| s.download_dir = Some(dir))
    }

    /// Whether trusted devices marked auto-accept skip the prompt.
    #[must_use]
    pub fn auto_accept_trusted(&self) -> bool {
        self.inner.auto_accept.load(Ordering::Relaxed)
    }

    /// Turns auto-accept for trusted devices on or off and saves it.
    ///
    /// # Errors
    /// Fails if settings can't be saved.
    pub fn set_auto_accept_trusted(&self, on: bool) -> Result<(), NodeError> {
        self.inner.auto_accept.store(on, Ordering::Relaxed);
        self.update_settings(|s| s.auto_accept_trusted = Some(on))
    }

    /// Past transfers, newest first.
    #[must_use]
    pub fn history(&self) -> Vec<HistoryEntry> {
        history::load(&self.inner.config.data_dir)
    }

    /// Deletes the transfer history.
    ///
    /// # Errors
    /// Fails if the file can't be written.
    pub fn clear_history(&self) -> Result<(), NodeError> {
        Ok(history::clear(&self.inner.config.data_dir)?)
    }

    /// Collects files and folders from disk and sends them. The paths are
    /// kept in the history so the transfer can be sent again. Blocks while it
    /// walks the folders: call it from a blocking-friendly context.
    ///
    /// # Errors
    /// Fails if a path can't be read, nothing is left to send, or the target
    /// is unknown.
    pub fn send_paths(&self, target: Target, roots: Vec<PathBuf>) -> Result<SessionId, NodeError> {
        let mut items = Vec::new();
        for root in &roots {
            items.append(&mut zenfy_transfer::collect_items(root)?);
        }
        if items.is_empty() {
            return Err(NodeError::InvalidSetting("selection: nothing to send"));
        }
        let session = self.send(target, items)?;
        if let Some(r) = lock(&self.inner.records).get_mut(&session) {
            r.roots = roots;
        }
        Ok(session)
    }

    fn update_settings(&self, f: impl FnOnce(&mut store::Settings)) -> Result<(), NodeError> {
        let dir = &self.inner.config.data_dir;
        let mut settings = store::load_settings(dir);
        f(&mut settings);
        Ok(store::save_settings(dir, &settings)?)
    }

    fn local(&self) -> LocalInfo {
        lock(&self.inner.local).clone()
    }

    fn start_discovery(&self, name: String) {
        if !self.inner.config.discovery {
            return;
        }
        let ann = Announcement {
            name,
            dtype: self.inner.config.dtype,
            port: self.inner.port,
        };
        match Discovery::start(
            self.inner.identity.clone(),
            &ann,
            &zenfy_discovery::Options {
                mdns_announce: self.inner.config.mdns_announce,
                ..zenfy_discovery::Options::default()
            },
        ) {
            Ok((d, events)) => {
                *lock(&self.inner.discovery) = Some(d);
                tokio::spawn(forward_discovery(self.clone(), events));
            }
            Err(e) => tracing::warn!("discovery unavailable: {e}"),
        }
    }

    /// The bound QUIC port.
    #[must_use]
    pub fn port(&self) -> u16 {
        self.inner.port
    }

    /// QR code contents for manual pairing at `ip`.
    #[must_use]
    pub fn pairing_uri(&self, ip: IpAddr) -> PairingUri {
        PairingUri {
            addr: SocketAddr::new(ip, self.inner.port),
            id: self.device_id(),
            fingerprint: self.fingerprint(),
        }
    }

    /// Devices currently seen on the network.
    #[must_use]
    pub fn peers(&self) -> Vec<DiscoveredPeer> {
        let mut v = lock(&self.inner.peers).all();
        // By ID: the order (and so each device's place on screen) stays the
        // same when a device is renamed or seen again.
        v.sort_by_key(|p| p.id.to_string());
        v
    }

    /// Trusted devices.
    #[must_use]
    pub fn trusted(&self) -> Vec<(DeviceId, store::TrustedPeer)> {
        lock(&self.inner.trust).list()
    }

    /// Forgets a trusted device. Returns whether it was trusted.
    ///
    /// # Errors
    /// Fails if the trust store cannot be saved.
    pub fn untrust(&self, id: DeviceId) -> Result<bool, NodeError> {
        Ok(lock(&self.inner.trust).remove(id)?)
    }

    /// Turns auto-accept on or off for a trusted device. Returns whether it is trusted.
    ///
    /// # Errors
    /// Fails if the trust store cannot be saved.
    pub fn set_auto_accept(&self, id: DeviceId, on: bool) -> Result<bool, NodeError> {
        Ok(lock(&self.inner.trust).set_auto_accept(id, on)?)
    }

    /// Starts sending `items` to `target`. Progress arrives as events.
    ///
    /// # Errors
    /// Fails immediately only if the target device is unknown.
    pub fn send(&self, target: Target, items: Vec<SendItem>) -> Result<SessionId, NodeError> {
        let (addrs, pin, expect_id) = match &target {
            Target::Peer(id) => {
                let peer = lock(&self.inner.peers)
                    .get(id)
                    .ok_or(NodeError::UnknownPeer)?;
                (peer.addrs, None, Some(*id))
            }
            Target::Addr(a) => (vec![*a], None, None),
            Target::Uri(u) => (vec![u.addr], Some(u.fingerprint), Some(u.id)),
        };
        let session = self.next_session();
        let peer_name = expect_id
            .and_then(|id| lock(&self.inner.peers).get(&id).map(|p| p.name))
            .unwrap_or_default();
        let record = Record {
            peer_id: expect_id,
            peer_name,
            items: items.iter().map(history_item).collect(),
            roots: Vec::new(),
        };
        lock(&self.inner.records).insert(session, record);
        let item_count = items.len();
        let (canceller, cancel_rx) = Canceller::new();
        lock(&self.inner.cancels).insert(session, canceller);
        let node = self.clone();
        tokio::spawn(async move {
            node.emit(Event::SessionStarted {
                session,
                role: Role::Sender,
            });
            let result = async {
                let (conn, addr) = connect_any(&node.inner.endpoint, &addrs, pin)
                    .await
                    .map_err(|e| (e, FailureKind::Unreachable))?;
                if let Some(id) = expect_id
                    && conn.fingerprint.device_id() != id
                {
                    conn.conn
                        .close(u32::from(cancel_reason::PROTOCOL).into(), b"identity");
                    return Err((
                        "a different device answered at that address".to_string(),
                        FailureKind::IdentityMismatch,
                    ));
                }
                if let Some(id) = expect_id {
                    lock(&node.inner.peers).worked(id, addr);
                }
                let delegate = Arc::new(NodeDelegate {
                    node: node.clone(),
                    session,
                    qr_verified: pin.is_some(),
                });
                let mut opts = SendOptions::new(node.local());
                opts.parallel = node.inner.config.parallel;
                opts.cancel = Some(cancel_rx);
                zenfy_transfer::send(&conn, items, opts, delegate)
                    .await
                    .map_err(|e| {
                        let kind = failure_kind(&e);
                        (e.to_string(), kind)
                    })
            }
            .await;
            node.finish(session, Role::Sender, item_count, result);
        });
        Ok(session)
    }

    /// Answers a pairing code prompt.
    ///
    /// # Errors
    /// Fails if no code is pending for `session`.
    pub fn confirm_pairing(&self, session: SessionId, matches: bool) -> Result<(), NodeError> {
        match lock(&self.inner.pending).remove(&session) {
            Some(Pending::Code(tx)) => {
                let _ = tx.send(matches);
                Ok(())
            }
            Some(other) => {
                lock(&self.inner.pending).insert(session, other);
                Err(NodeError::NoPending)
            }
            None => Err(NodeError::NoPending),
        }
    }

    /// Accepts an incoming offer: all items, or the given IDs.
    ///
    /// # Errors
    /// Fails if no offer is pending for `session`.
    pub fn accept(&self, session: SessionId, ids: Option<Vec<u32>>) -> Result<(), NodeError> {
        self.answer_offer(session, ids.map_or(OfferAnswer::All, OfferAnswer::Only))
    }

    /// Declines an incoming offer.
    ///
    /// # Errors
    /// Fails if no offer is pending for `session`.
    pub fn decline(&self, session: SessionId) -> Result<(), NodeError> {
        self.answer_offer(session, OfferAnswer::Decline)
    }

    fn answer_offer(&self, session: SessionId, answer: OfferAnswer) -> Result<(), NodeError> {
        match lock(&self.inner.pending).remove(&session) {
            Some(Pending::Offer(tx)) => {
                let _ = tx.send(answer);
                Ok(())
            }
            Some(other) => {
                lock(&self.inner.pending).insert(session, other);
                Err(NodeError::NoPending)
            }
            None => Err(NodeError::NoPending),
        }
    }

    /// Cancels a running session.
    pub fn cancel(&self, session: SessionId) {
        if let Some(c) = lock(&self.inner.cancels).get(&session) {
            c.cancel();
        }
        // Also release a pending decision, if any.
        match lock(&self.inner.pending).remove(&session) {
            Some(Pending::Code(tx)) => {
                let _ = tx.send(false);
            }
            Some(Pending::Offer(tx)) => {
                let _ = tx.send(OfferAnswer::Decline);
            }
            None => {}
        }
    }

    /// Stops discovery and closes all connections.
    pub async fn shutdown(&self) {
        if let Some(mut d) = lock(&self.inner.discovery).take() {
            d.stop();
        }
        self.inner.endpoint.close();
        let _ = tokio::time::timeout(Duration::from_secs(2), self.inner.endpoint.wait_idle()).await;
    }

    fn next_session(&self) -> SessionId {
        self.inner.next.fetch_add(1, Ordering::Relaxed)
    }

    fn emit(&self, e: Event) {
        self.note(&e);
        let _ = self.inner.events.send(e);
    }

    fn finish(
        &self,
        session: SessionId,
        role: Role,
        item_count: usize,
        result: Result<SessionOutcome, (String, FailureKind)>,
    ) {
        lock(&self.inner.cancels).remove(&session);
        lock(&self.inner.pending).remove(&session);
        let record = lock(&self.inner.records)
            .remove(&session)
            .unwrap_or_default();
        self.record_history(role, item_count, record, &result);
        match result {
            Ok(outcome) => self.emit(Event::SessionDone {
                session,
                role,
                outcome,
            }),
            Err((error, kind)) => self.emit(Event::SessionFailed {
                session,
                role,
                error,
                kind,
            }),
        }
    }
}

impl Node {
    /// Writes a finished session to the history. Receive sessions that never
    /// reached an offer (a busy or refused connection) are not recorded.
    fn record_history(
        &self,
        role: Role,
        item_count: usize,
        record: Record,
        result: &Result<SessionOutcome, (String, FailureKind)>,
    ) {
        if role == Role::Receiver && record.items.is_empty() && result.is_err() {
            return;
        }
        let (peer_id, peer_name) = match result {
            Ok(o) => (Some(o.peer.id), o.peer.name.clone()),
            Err(_) => (record.peer_id, record.peer_name),
        };
        let ok = result.as_ref().ok();
        let entry = HistoryEntry {
            time: SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .map_or(0, |d| d.as_secs()),
            direction: match role {
                Role::Sender => Direction::Sent,
                Role::Receiver => Direction::Received,
            },
            peer_id: peer_id.map(|id| id.to_string()),
            peer_name,
            items: record.items,
            item_count: item_count.max(ok.map_or(0, |o| o.completed.len() + o.failed.len())),
            completed: ok.map_or(0, |o| o.completed.len()),
            failed: ok.map_or(0, |o| o.failed.len()),
            bytes: ok.map_or(0, |o| o.bytes),
            failure: result.as_ref().err().map(|(_, k)| k.as_str().to_owned()),
            roots: record.roots,
        };
        if let Err(e) = history::append(&self.inner.config.data_dir, entry) {
            tracing::warn!("could not save history: {e}");
        }
    }

    /// Updates history bookkeeping from an event about to be emitted.
    fn note(&self, e: &Event) {
        match e {
            Event::IncomingOffer {
                session,
                peer,
                items,
                ..
            } => {
                let record = Record {
                    peer_id: Some(peer.id),
                    peer_name: peer.name.clone(),
                    items: items
                        .iter()
                        .map(|i| HistoryItem {
                            name: i.rel_path.clone(),
                            size: i.size,
                            path: None,
                        })
                        .collect(),
                    roots: Vec::new(),
                };
                lock(&self.inner.records).insert(*session, record);
            }
            Event::ItemCompleted {
                session,
                item_id,
                path: Some(path),
            } => {
                if let Some(item) = lock(&self.inner.records)
                    .get_mut(session)
                    .and_then(|r| r.items.get_mut(*item_id as usize))
                {
                    item.path = Some(path.clone());
                }
            }
            _ => {}
        }
    }
}

fn history_item(i: &SendItem) -> HistoryItem {
    HistoryItem {
        name: i.rel_path.clone(),
        size: i.size,
        path: None,
    }
}

impl FailureKind {
    /// Stable camelCase name, used in the history and by the UI.
    #[must_use]
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Declined => "declined",
            Self::Cancelled => "cancelled",
            Self::PairingFailed => "pairingFailed",
            Self::Unreachable => "unreachable",
            Self::IdentityMismatch => "identityMismatch",
            Self::Incompatible => "incompatible",
            Self::Other => "other",
        }
    }
}

fn bind(identity: &Identity, config: &Config) -> Result<Endpoint, NodeError> {
    let ports: Vec<u16> = match config.port {
        Some(p) => vec![p],
        None => vec![DEFAULT_QUIC_PORT, 0],
    };
    let mut last = None;
    for port in ports {
        for ip in [config.bind_ip, IpAddr::V4(Ipv4Addr::UNSPECIFIED)] {
            match Endpoint::bind(identity, SocketAddr::new(ip, port), &config.tuning) {
                Ok(ep) => return Ok(ep),
                Err(e) => last = Some(e),
            }
        }
    }
    Err(last.map_or_else(
        || NodeError::Io(std::io::Error::other("no address to bind")),
        NodeError::Transfer,
    ))
}

/// How long one address may take to answer.
const CONNECT_TIMEOUT: Duration = Duration::from_secs(5);
/// Head start each address gets before the next one is tried alongside it.
const CONNECT_STAGGER: Duration = Duration::from_millis(250);

/// Connects to the first address that answers. Addresses are tried in
/// order, each starting [`CONNECT_STAGGER`] after the one before, and race:
/// a dead address (an old IP, a VPN, an unscoped IPv6 link-local one) no
/// longer costs a full timeout before the next is tried.
async fn connect_any(
    ep: &Endpoint,
    addrs: &[SocketAddr],
    pin: Option<Fingerprint>,
) -> Result<(PeerConnection, SocketAddr), String> {
    let mut tries = tokio::task::JoinSet::new();
    for (i, addr) in addrs.iter().copied().enumerate() {
        let ep = ep.clone();
        let delay = CONNECT_STAGGER * u32::try_from(i).unwrap_or(u32::MAX);
        tries.spawn(async move {
            tokio::time::sleep(delay).await;
            match tokio::time::timeout(CONNECT_TIMEOUT, ep.connect(addr, pin)).await {
                Ok(Ok(c)) => Ok((c, addr)),
                Ok(Err(e)) => Err(e.to_string()),
                Err(_) => Err(format!("{addr}: timed out")),
            }
        });
    }
    let mut last = "no address".to_string();
    while let Some(done) = tries.join_next().await {
        match done {
            Ok(Ok(won)) => {
                // Dropping the set aborts the slower attempts.
                return Ok(won);
            }
            Ok(Err(e)) => last = e,
            Err(e) => last = e.to_string(),
        }
    }
    Err(last)
}

fn failure_kind(e: &zenfy_transfer::SessionError) -> FailureKind {
    use zenfy_transfer::SessionError as E;
    match e {
        E::Declined => FailureKind::Declined,
        E::Cancelled { reason, .. } if *reason == cancel_reason::DECLINED => FailureKind::Declined,
        E::Cancelled { reason, .. } if *reason == cancel_reason::PAIRING_FAILED => {
            FailureKind::PairingFailed
        }
        E::Cancelled { .. } => FailureKind::Cancelled,
        E::PairingFailed => FailureKind::PairingFailed,
        E::IdentityMismatch => FailureKind::IdentityMismatch,
        E::Incompatible(_) => FailureKind::Incompatible,
        E::Connection(_) | E::Timeout => FailureKind::Unreachable,
        _ => FailureKind::Other,
    }
}

/// How often [`nudge_loop`] pokes every discovered peer. Well under the
/// ~60 s a stateful firewall keeps a UDP flow open.
const NUDGE_EVERY: Duration = Duration::from_secs(15);

/// Keeps firewalls open for peers that want to connect to us first: sends a
/// tiny datagram from the QUIC socket to each discovered peer (see
/// [`Endpoint::nudge`]). Without it, a Windows PC whose firewall blocks Zenfy
/// can only receive from a device it sent to recently. Stops with the node.
async fn nudge_loop(inner: std::sync::Weak<Inner>) {
    let mut tick = tokio::time::interval(NUDGE_EVERY);
    tick.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Delay);
    loop {
        tick.tick().await;
        let Some(inner) = inner.upgrade() else { return };
        let addrs: Vec<SocketAddr> = lock(&inner.peers)
            .all()
            .into_iter()
            .flat_map(|p| p.addrs)
            .collect();
        for a in addrs {
            inner.endpoint.nudge(a);
        }
    }
}

async fn forward_discovery(node: Node, mut events: mpsc::Receiver<DiscoveryEvent>) {
    while let Some(ev) = events.recv().await {
        let change = match ev {
            DiscoveryEvent::Found(p) => lock(&node.inner.peers).found(p),
            DiscoveryEvent::Lost(id, source) => lock(&node.inner.peers).lost(id, source),
        };
        match change {
            Change::None => {}
            Change::Found(p) => {
                for a in &p.addrs {
                    node.inner.endpoint.nudge(*a);
                }
                // Keep the trust list's name current when a trusted device
                // is renamed. Trust is tied to the device's key, not its name.
                if let Err(e) = lock(&node.inner.trust).rename(p.id, &p.name) {
                    tracing::warn!("could not save trust store: {e}");
                }
                node.emit(Event::PeerFound(p));
            }
            Change::Lost(id) => node.emit(Event::PeerLost(id)),
        }
    }
}

async fn accept_loop(node: Node) {
    while let Some(incoming) = node.inner.endpoint.accept().await {
        let node = node.clone();
        tokio::spawn(async move {
            let Ok(Ok(conn)) =
                tokio::time::timeout(Duration::from_secs(10), incoming.establish()).await
            else {
                return;
            };
            let from = conn.fingerprint.device_id();
            // One incoming session per device at a time (offer rate limit).
            if !lock(&node.inner.receiving_from).insert(from) {
                conn.conn
                    .close(u32::from(cancel_reason::RATE_LIMITED).into(), b"busy");
                return;
            }
            let session = node.next_session();
            let (canceller, cancel_rx) = Canceller::new();
            lock(&node.inner.cancels).insert(session, canceller);
            node.emit(Event::SessionStarted {
                session,
                role: Role::Receiver,
            });
            let delegate = Arc::new(NodeDelegate {
                node: node.clone(),
                session,
                qr_verified: false,
            });
            let mut opts = ReceiveOptions::new(node.local(), node.download_dir());
            opts.cancel = Some(cancel_rx);
            let result = zenfy_transfer::receive(&conn, opts, delegate)
                .await
                .map_err(|e| {
                    let kind = failure_kind(&e);
                    (e.to_string(), kind)
                });
            lock(&node.inner.receiving_from).remove(&from);
            let offered = lock(&node.inner.records)
                .get(&session)
                .map_or(0, |r| r.items.len());
            node.finish(session, Role::Receiver, offered, result);
        });
    }
}

struct NodeDelegate {
    node: Node,
    session: SessionId,
    /// The fingerprint was pinned from a scanned QR code.
    qr_verified: bool,
}

impl NodeDelegate {
    fn trust_state(&self, peer: &PeerInfo) -> TrustState {
        lock(&self.node.inner.trust).state(peer.id, peer.fingerprint)
    }

    fn trust(&self, peer: &PeerInfo) {
        if let Err(e) = lock(&self.node.inner.trust).trust(peer.id, peer.fingerprint, &peer.name) {
            tracing::warn!("could not save trust store: {e}");
        }
        self.node.emit(Event::Paired { peer: peer.clone() });
    }

    async fn wait<T>(&self, pending: Pending, rx: oneshot::Receiver<T>) -> Option<T> {
        lock(&self.node.inner.pending).insert(self.session, pending);
        let r = tokio::time::timeout(self.node.inner.config.decision_timeout, rx).await;
        lock(&self.node.inner.pending).remove(&self.session);
        r.ok()?.ok()
    }
}

impl Delegate for NodeDelegate {
    #[allow(clippy::unused_async_trait_impl)] // the trait is async for delegates that wait
    async fn on_peer(&self, role: Role, peer: &PeerInfo) -> PeerDecision {
        let state = self.trust_state(peer);
        if state == TrustState::Trusted
            && let Err(e) = lock(&self.node.inner.trust).rename(peer.id, &peer.name)
        {
            tracing::warn!("could not save trust store: {e}");
        }
        match state {
            TrustState::Changed => {
                self.node.emit(Event::FingerprintChanged {
                    session: self.session,
                    peer: peer.clone(),
                });
                PeerDecision::Pair
            }
            TrustState::Unknown if role == Role::Sender && self.qr_verified => {
                // Scanning the QR code verified the key (ADR 0006).
                self.trust(peer);
                PeerDecision::Proceed
            }
            TrustState::Unknown
                if role == Role::Sender && self.node.inner.config.verify_new_peers =>
            {
                PeerDecision::Pair
            }
            TrustState::Trusted | TrustState::Unknown => PeerDecision::Proceed,
        }
    }

    async fn confirm_code(&self, peer: &PeerInfo, code: &PairingCode) -> bool {
        let (tx, rx) = oneshot::channel();
        self.node.emit(Event::PairingCode {
            session: self.session,
            peer: peer.clone(),
            code: code.clone(),
        });
        self.wait(Pending::Code(tx), rx).await.unwrap_or(false)
    }

    fn on_paired(&self, peer: &PeerInfo) {
        self.trust(peer);
    }

    async fn on_offer(
        &self,
        peer: &PeerInfo,
        items: &[IncomingItem],
        _paired: bool,
    ) -> OfferDecision {
        let all: Vec<u32> = items.iter().filter(|i| i.path_ok).map(|i| i.id).collect();
        let verified = self.trust_state(peer) == TrustState::Trusted;
        if verified
            && self.node.auto_accept_trusted()
            && lock(&self.node.inner.trust).auto_accept(peer.id)
        {
            return OfferDecision::Accept(all);
        }
        let (tx, rx) = oneshot::channel();
        self.node.emit(Event::IncomingOffer {
            session: self.session,
            peer: peer.clone(),
            items: items.to_vec(),
            verified,
        });
        match self.wait(Pending::Offer(tx), rx).await {
            Some(OfferAnswer::All) => OfferDecision::Accept(all),
            Some(OfferAnswer::Only(ids)) => OfferDecision::Accept(ids),
            Some(OfferAnswer::Decline) | None => OfferDecision::Decline,
        }
    }

    fn on_event(&self, event: SessionEvent) {
        let session = self.session;
        self.node.emit(match event {
            SessionEvent::Progress {
                item_id,
                done,
                total,
            } => Event::Progress {
                session,
                item_id,
                done,
                total,
            },
            SessionEvent::ItemCompleted { item_id, path } => Event::ItemCompleted {
                session,
                item_id,
                path,
            },
            SessionEvent::ItemFailed { item_id, reason } => Event::ItemFailed {
                session,
                item_id,
                reason,
            },
            SessionEvent::TextReceived { text, .. } => Event::TextReceived { session, text },
        });
    }
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used)]

    use super::*;

    fn node() -> (Node, tempfile::TempDir) {
        let data = tempfile::tempdir().unwrap();
        let mut cfg = Config::new(data.path().join("d"), data.path().join("dl"));
        cfg.discovery = false;
        cfg.port = Some(0);
        cfg.bind_ip = IpAddr::V4(Ipv4Addr::LOCALHOST);
        let (node, _events) = Node::start(cfg).unwrap();
        (node, data)
    }

    /// A dead address listed first no longer costs a full timeout.
    #[tokio::test]
    async fn connect_any_races_past_a_dead_address() {
        let (a, _da) = node();
        let (b, _db) = node();
        // A UDP port nobody listens on: QUIC gets no answer and would wait.
        let dead = std::net::UdpSocket::bind("127.0.0.1:0").unwrap();
        let dead_addr = dead.local_addr().unwrap();
        let live = SocketAddr::new(IpAddr::V4(Ipv4Addr::LOCALHOST), b.port());
        let started = std::time::Instant::now();
        let (conn, used) = connect_any(&a.inner.endpoint, &[dead_addr, live], None)
            .await
            .unwrap();
        assert_eq!(used, live);
        assert_eq!(conn.fingerprint.device_id(), b.device_id());
        assert!(
            started.elapsed() < Duration::from_secs(2),
            "{:?}",
            started.elapsed()
        );
    }
}
