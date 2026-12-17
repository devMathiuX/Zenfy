//! Receiver side of a session.

use std::collections::{HashMap, HashSet};
use std::io::{Read, Seek, SeekFrom, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, UNIX_EPOCH};

use bytes::Bytes;
use tokio::sync::{mpsc, oneshot, watch};
use tokio::task::JoinSet;
use zenfy_proto::path::{sanitize, with_collision_suffix};
use zenfy_proto::{
    Answer, BATCH_MAX_FILE, BATCH_STREAM_ID, DeviceId, ItemAck, ItemKind, Message, OfferItem,
    STREAM_HEADER_LEN, StreamHeader, cancel_reason, cap,
};

use crate::CHUNK_SIZE;
use crate::control::{read_msg, spawn_reader, spawn_writer, write_msg};
use crate::endpoint::PeerConnection;
use crate::part::{self, CHECKPOINT_BYTES, PartMeta};
use crate::send::close_code;
use crate::session::{
    Delegate, IncomingItem, LocalInfo, OfferDecision, PeerDecision, Role, SessionError,
    SessionEvent, SessionOutcome, cancelled, close_with, pair_as_responder, peer_from_hello,
};

/// Options for [`receive`].
#[derive(Debug, Clone)]
pub struct ReceiveOptions {
    /// Our identity.
    pub local: LocalInfo,
    /// Folder where received items are saved.
    pub dest_dir: PathBuf,
    /// Allow resuming partial files.
    pub resume: bool,
    /// Optional cancellation (see [`crate::Canceller`]).
    pub cancel: Option<watch::Receiver<Option<u16>>>,
}

impl ReceiveOptions {
    /// Default options.
    #[must_use]
    pub fn new(local: LocalInfo, dest_dir: PathBuf) -> Self {
        Self {
            local,
            dest_dir,
            resume: true,
            cancel: None,
        }
    }
}

type HashResult = Result<[u8; 32], SessionError>;

struct Plan {
    final_path: PathBuf,
    part: PathBuf,
    size: u64,
    offset: u64,
    meta: PartMeta,
    done_tx: Mutex<Option<oneshot::Sender<HashResult>>>,
    done_rx: Mutex<Option<oneshot::Receiver<HashResult>>>,
}

/// Receives one session on an accepted connection.
///
/// # Errors
/// Returns why the session ended early.
pub async fn receive<D: Delegate>(
    conn: &PeerConnection,
    mut opts: ReceiveOptions,
    delegate: Arc<D>,
) -> Result<SessionOutcome, SessionError> {
    let mut cancel = opts.cancel.take();
    let work = run(conn, &opts, delegate);
    let result = match cancel.as_mut() {
        Some(rx) => tokio::select! {
            r = work => r,
            reason = cancelled(rx) => Err(SessionError::Cancelled { reason, by_peer: false }),
        },
        None => work.await,
    };
    if let Err(e) = &result
        && !matches!(e, SessionError::Declined)
    {
        close_with(&conn.conn, close_code(e));
    }
    result
}

#[allow(clippy::too_many_lines)] // one linear protocol flow; splitting hurts readability
async fn run<D: Delegate>(
    pc: &PeerConnection,
    opts: &ReceiveOptions,
    delegate: Arc<D>,
) -> Result<SessionOutcome, SessionError> {
    let conn = &pc.conn;
    let (mut send, mut recv) = tokio::time::timeout(Duration::from_secs(30), conn.accept_bi())
        .await
        .map_err(|_| SessionError::Timeout)??;
    let Message::Hello(hello) = read_msg(&mut recv).await? else {
        return Err(SessionError::Protocol("expected Hello".into()));
    };
    let peer = peer_from_hello(&hello, pc.fingerprint, pc.addr)?;
    let decision = delegate.on_peer(Role::Receiver, &peer).await;
    if let PeerDecision::Reject(reason) = decision {
        return Err(SessionError::Cancelled {
            reason,
            by_peer: false,
        });
    }
    let pair_required = decision == PeerDecision::Pair;
    write_msg(&mut send, &opts.local.to_hello(pair_required)).await?;

    let mut verified = false;
    let mut msg = read_msg(&mut recv).await?;
    if let Message::PairCommit(c) = &msg {
        pair_as_responder(
            &mut send,
            &mut recv,
            opts.local.fingerprint,
            &peer,
            c.commitment,
            &*delegate,
        )
        .await?;
        verified = true;
        msg = read_msg(&mut recv).await?;
    } else if pair_required {
        return Err(SessionError::PairingFailed);
    }
    let offer = match msg {
        Message::Offer(o) => o,
        Message::Cancel(c) => {
            return Err(SessionError::Cancelled {
                reason: c.reason,
                by_peer: true,
            });
        }
        _ => return Err(SessionError::Protocol("expected Offer".into())),
    };

    let incoming: Vec<IncomingItem> = offer.items.iter().map(incoming_item).collect();
    let decision = delegate.on_offer(&peer, &incoming, verified).await;
    let wanted: HashSet<u32> = match decision {
        OfferDecision::Decline => HashSet::new(),
        OfferDecision::Accept(ids) => ids.into_iter().collect(),
    };
    let accepted_items: Vec<&OfferItem> = offer
        .items
        .iter()
        .zip(&incoming)
        .filter(|(item, inc)| inc.path_ok && wanted.contains(&item.id))
        .map(|(item, _)| item)
        .collect();

    if accepted_items.is_empty() {
        let answer = Answer {
            session_id: offer.session_id,
            accepted: vec![],
            resume: vec![],
            ext: vec![],
        };
        write_msg(&mut send, &Message::Answer(answer)).await?;
        let _ = send.finish();
        // The sender closes after reading the answer.
        let _ = tokio::time::timeout(Duration::from_secs(5), conn.closed()).await;
        return Err(SessionError::Declined);
    }

    let resume_ok = opts.resume && peer.caps.contains(&cap::RESUME);
    let dest = std::fs::canonicalize(&opts.dest_dir)?;
    let mut plans: HashMap<u32, Plan> = HashMap::new();
    let mut resume = Vec::new();
    for item in accepted_items.iter().filter(|i| i.kind == ItemKind::File) {
        let comps = sanitize(&item.rel_path).map_err(|e| SessionError::Protocol(e.to_string()))?;
        let final_path = comps.iter().fold(dest.clone(), |p, c| p.join(c));
        let part_path = part::part_path(&final_path);
        let offset = if resume_ok {
            part::resume_offset(&part_path, peer.id, &item.rel_path, item.size, item.mtime)
                .unwrap_or(0)
        } else {
            0
        };
        if offset > 0 {
            resume.push((item.id, offset));
        }
        let (tx, rx) = oneshot::channel();
        plans.insert(
            item.id,
            Plan {
                meta: meta_for(peer.id, item, offset),
                final_path,
                part: part_path,
                size: item.size,
                offset,
                done_tx: Mutex::new(Some(tx)),
                done_rx: Mutex::new(Some(rx)),
            },
        );
    }
    let answer = Answer {
        session_id: offer.session_id,
        accepted: accepted_items.iter().map(|i| i.id).collect(),
        resume,
        ext: vec![],
    };
    write_msg(&mut send, &Message::Answer(answer)).await?;

    let (writer, writer_task) = spawn_writer(send);
    let (mut control, reader_task) = spawn_reader(recv);
    let _abort_reader = AbortOnDrop(reader_task);
    let mut completed = Vec::new();
    let mut failed = Vec::new();

    // Text and directory items complete immediately.
    for item in &accepted_items {
        let ok = match item.kind {
            ItemKind::Text => {
                let text = item.text.clone().unwrap_or_default();
                delegate.on_event(SessionEvent::TextReceived {
                    item_id: item.id,
                    text,
                });
                true
            }
            ItemKind::Dir => {
                let comps =
                    sanitize(&item.rel_path).map_err(|e| SessionError::Protocol(e.to_string()))?;
                let dir = comps.iter().fold(dest.clone(), |p, c| p.join(c));
                std::fs::create_dir_all(&dir).is_ok() && contained(&dest, &dir)
            }
            ItemKind::File => continue,
        };
        let error = (!ok).then_some(cancel_reason::IO);
        writer
            .send(Message::ItemAck(ItemAck {
                item_id: item.id,
                ok,
                error,
                ext: vec![],
            }))
            .await
            .map_err(|_| SessionError::Stream("control writer closed".into()))?;
        if ok {
            completed.push(item.id);
            delegate.on_event(SessionEvent::ItemCompleted {
                item_id: item.id,
                path: None,
            });
        } else {
            failed.push((item.id, cancel_reason::IO));
        }
    }

    let plans = Arc::new(plans);
    let bytes = Arc::new(AtomicU64::new(0));
    let rename_lock = Arc::new(tokio::sync::Mutex::new(()));
    let dirs = Arc::new(DirCache::default());
    let mut data: JoinSet<Result<(), SessionError>> = JoinSet::new();
    let mut finals: JoinSet<(u32, Result<PathBuf, u16>)> = JoinSet::new();

    loop {
        tokio::select! {
            msg = control.recv() => match msg.ok_or_else(|| SessionError::Stream("control stream closed".into()))?? {
                Message::ItemDone(done) => {
                    let plans = plans.clone();
                    let rx = plans
                        .get(&done.item_id)
                        .and_then(|p| p.done_rx.lock().ok()?.take())
                        .ok_or_else(|| SessionError::Protocol("ItemDone for unknown item".into()))?;
                    let (writer, delegate, dest, lock) = (writer.clone(), delegate.clone(), dest.clone(), rename_lock.clone());
                    finals.spawn(async move {
                        let id = done.item_id;
                        let result = match rx.await {
                            Ok(Ok(hash)) if hash == done.blake3 => {
                                let plan = &plans[&id];
                                let _guard = lock.lock().await;
                                finalize(plan, &dest).map_err(|_| cancel_reason::IO)
                            }
                            Ok(Ok(_)) => {
                                part::remove(&plans[&id].part);
                                Err(cancel_reason::INTEGRITY)
                            }
                            _ => Err(cancel_reason::IO),
                        };
                        let ack = ItemAck { item_id: id, ok: result.is_ok(), error: result.as_ref().err().copied(), ext: vec![] };
                        let _ = writer.send(Message::ItemAck(ack)).await;
                        match &result {
                            Ok(path) => delegate.on_event(SessionEvent::ItemCompleted { item_id: id, path: Some(path.clone()) }),
                            Err(reason) => delegate.on_event(SessionEvent::ItemFailed { item_id: id, reason: *reason }),
                        }
                        (id, result)
                    });
                }
                Message::SessionDone(_) => break,
                Message::Cancel(c) => return Err(SessionError::Cancelled { reason: c.reason, by_peer: true }),
                _ => return Err(SessionError::Protocol("unexpected message".into())),
            },
            // A batch stream carries many items, so the stream count is not
            // known up front: accept until SessionDone.
            stream = conn.accept_uni() => {
                let stream = stream.map_err(SessionError::from_conn)?;
                data.spawn(recv_file(stream, plans.clone(), dirs.clone(), dest.clone(), delegate.clone(), bytes.clone()));
            }
            Some(joined) = data.join_next(), if !data.is_empty() => {
                joined.map_err(|e| SessionError::Stream(e.to_string()))??;
            }
            Some(joined) = finals.join_next(), if !finals.is_empty() => {
                let (id, r) = joined.map_err(|e| SessionError::Stream(e.to_string()))?;
                match r { Ok(_) => completed.push(id), Err(reason) => failed.push((id, reason)) }
            }
        }
    }
    while let Some(joined) = finals.join_next().await {
        let (id, r) = joined.map_err(|e| SessionError::Stream(e.to_string()))?;
        match r {
            Ok(_) => completed.push(id),
            Err(reason) => failed.push((id, reason)),
        }
    }
    drop(writer);
    writer_task
        .await
        .map_err(|e| SessionError::Stream(e.to_string()))??;
    conn.close(0u32.into(), b"done");
    Ok(SessionOutcome {
        peer,
        completed,
        failed,
        bytes: bytes.load(Ordering::Relaxed),
    })
}

fn incoming_item(item: &OfferItem) -> IncomingItem {
    IncomingItem {
        id: item.id,
        rel_path: item.rel_path.clone(),
        kind: item.kind,
        size: item.size,
        mime: item.mime.clone(),
        text: item.text.clone(),
        path_ok: item.kind == ItemKind::Text || sanitize(&item.rel_path).is_ok(),
    }
}

fn meta_for(sender: DeviceId, item: &OfferItem, offset: u64) -> PartMeta {
    PartMeta {
        version: 1,
        sender,
        rel_path: item.rel_path.clone(),
        size: item.size,
        mtime: item.mtime,
        offset,
    }
}

/// Files smaller than this are not fsynced one by one (ADR 0009).
const SYNC_MIN_BYTES: u64 = 1 << 20;

/// Directories already created and checked in this session.
#[derive(Default)]
struct DirCache(Mutex<HashSet<PathBuf>>);

impl DirCache {
    /// Creates `dir` if needed and checks it is inside `dest`. Cached per directory.
    fn ensure(&self, dest: &Path, dir: &Path) -> std::io::Result<bool> {
        if self.0.lock().is_ok_and(|d| d.contains(dir)) {
            return Ok(true);
        }
        std::fs::create_dir_all(dir)?;
        let ok = contained(dest, dir);
        if ok && let Ok(mut d) = self.0.lock() {
            d.insert(dir.to_path_buf());
        }
        Ok(ok)
    }
}

/// Whether `path`'s real location is inside `dest` (guards against symlinks).
fn contained(dest: &Path, path: &Path) -> bool {
    std::fs::canonicalize(path).is_ok_and(|p| p.starts_with(dest))
}

async fn recv_file<D: Delegate>(
    mut stream: quinn::RecvStream,
    plans: Arc<HashMap<u32, Plan>>,
    dirs: Arc<DirCache>,
    dest: PathBuf,
    delegate: Arc<D>,
    bytes: Arc<AtomicU64>,
) -> Result<(), SessionError> {
    let mut header = [0u8; STREAM_HEADER_LEN];
    stream
        .read_exact(&mut header)
        .await
        .map_err(SessionError::from_read_exact)?;
    let header = StreamHeader::decode(&header);
    if header.item_id == BATCH_STREAM_ID {
        return recv_batch(
            stream,
            header.offset,
            &plans,
            &dirs,
            &dest,
            &*delegate,
            &bytes,
        )
        .await;
    }
    let plan = plans
        .get(&header.item_id)
        .ok_or_else(|| SessionError::Protocol("stream for unknown item".into()))?;
    let done_tx = plan
        .done_tx
        .lock()
        .ok()
        .and_then(|mut t| t.take())
        .ok_or_else(|| SessionError::Protocol("duplicate stream".into()))?;
    if header.offset != plan.offset {
        return Err(SessionError::Protocol("unexpected stream offset".into()));
    }
    let parent = plan
        .part
        .parent()
        .map_or_else(|| dest.clone(), Path::to_path_buf);
    if !dirs.ensure(&dest, &parent)? {
        let _ = done_tx.send(Err(SessionError::Protocol(
            "path escapes destination".into(),
        )));
        return Ok(());
    }

    let (tx, rx) = mpsc::channel::<Bytes>(4);
    let (part_path, offset, size, meta) =
        (plan.part.clone(), plan.offset, plan.size, plan.meta.clone());
    let writer =
        tokio::task::spawn_blocking(move || write_part(&part_path, offset, size, meta, rx));

    let mut done = offset;
    let mut net_error = None;
    loop {
        match stream.read_chunk(CHUNK_SIZE, true).await {
            Ok(Some(chunk)) => {
                let n = chunk.bytes.len() as u64;
                done += n;
                if done > size {
                    net_error = Some(SessionError::Protocol("more data than offered".into()));
                    break;
                }
                bytes.fetch_add(n, Ordering::Relaxed);
                if tx.send(chunk.bytes).await.is_err() {
                    break;
                }
                delegate.on_event(SessionEvent::Progress {
                    item_id: header.item_id,
                    done,
                    total: size,
                });
            }
            Ok(None) => break,
            Err(e) => {
                net_error = Some(match e {
                    quinn::ReadError::ConnectionLost(c) => SessionError::from_conn(c),
                    other => SessionError::Stream(other.to_string()),
                });
                break;
            }
        }
    }
    drop(tx);
    let written = writer
        .await
        .map_err(|e| SessionError::Stream(e.to_string()))?;
    if let Some(e) = net_error {
        let _ = done_tx.send(Err(SessionError::Stream("stream failed".into())));
        return Err(e);
    }
    let _ = done_tx.send(written.map_err(SessionError::Io));
    Ok(())
}

/// One file of a batch stream, handed to the batch's blocking writer.
struct BatchFile {
    item_id: u32,
    part: PathBuf,
    mtime: Option<u64>,
    data: Bytes,
    done_tx: oneshot::Sender<Result<[u8; 32], SessionError>>,
}

/// Receives a batch stream (PROTOCOL.md §7.1): `count` records of
/// `StreamHeader { item_id, offset: len }` followed by `len` bytes.
async fn recv_batch<D: Delegate>(
    mut stream: quinn::RecvStream,
    count: u64,
    plans: &HashMap<u32, Plan>,
    dirs: &DirCache,
    dest: &Path,
    delegate: &D,
    bytes: &AtomicU64,
) -> Result<(), SessionError> {
    if count == 0 || count > plans.len() as u64 {
        return Err(SessionError::Protocol("bad batch length".into()));
    }
    let (tx, mut rx) = mpsc::channel::<BatchFile>(16);
    let writer = tokio::task::spawn_blocking(move || {
        while let Some(f) = rx.blocking_recv() {
            let result = write_small(&f.part, f.mtime, &f.data).map_err(SessionError::Io);
            let _ = f.done_tx.send(result);
        }
    });
    let mut result = Ok(());
    for _ in 0..count {
        match recv_batch_record(&mut stream, plans, dirs, dest).await {
            Ok(Some(file)) => {
                let (item_id, n) = (file.item_id, file.data.len() as u64);
                bytes.fetch_add(n, Ordering::Relaxed);
                if tx.send(file).await.is_err() {
                    break;
                }
                delegate.on_event(SessionEvent::Progress {
                    item_id,
                    done: n,
                    total: n,
                });
            }
            Ok(None) => {}
            Err(e) => {
                result = Err(e);
                break;
            }
        }
    }
    drop(tx);
    writer
        .await
        .map_err(|e| SessionError::Stream(e.to_string()))?;
    result
}

/// Reads one record of a batch stream. `None` when its path was refused
/// (the item is failed through its `done_tx`).
async fn recv_batch_record(
    stream: &mut quinn::RecvStream,
    plans: &HashMap<u32, Plan>,
    dirs: &DirCache,
    dest: &Path,
) -> Result<Option<BatchFile>, SessionError> {
    let mut header = [0u8; STREAM_HEADER_LEN];
    stream
        .read_exact(&mut header)
        .await
        .map_err(SessionError::from_read_exact)?;
    let header = StreamHeader::decode(&header);
    let plan = plans
        .get(&header.item_id)
        .ok_or_else(|| SessionError::Protocol("batch record for unknown item".into()))?;
    if plan.offset != 0 || header.offset != plan.size || plan.size > BATCH_MAX_FILE {
        return Err(SessionError::Protocol("bad batch record length".into()));
    }
    let done_tx = plan
        .done_tx
        .lock()
        .ok()
        .and_then(|mut t| t.take())
        .ok_or_else(|| SessionError::Protocol("duplicate stream".into()))?;
    let len = usize::try_from(plan.size).map_err(|_| SessionError::Protocol("too big".into()))?;
    let mut data = vec![0u8; len];
    stream
        .read_exact(&mut data)
        .await
        .map_err(SessionError::from_read_exact)?;
    let parent = plan.part.parent().unwrap_or(dest);
    if !dirs.ensure(dest, parent)? {
        let _ = done_tx.send(Err(SessionError::Protocol(
            "path escapes destination".into(),
        )));
        return Ok(None);
    }
    Ok(Some(BatchFile {
        item_id: header.item_id,
        part: plan.part.clone(),
        mtime: plan.meta.mtime,
        data: Bytes::from(data),
        done_tx,
    }))
}

/// Writes a small file in one go. Not fsynced (ADR 0009).
fn write_small(part: &Path, mtime: Option<u64>, data: &[u8]) -> std::io::Result<[u8; 32]> {
    let mut file = std::fs::File::create(part)?;
    file.write_all(data)?;
    if let Some(mtime) = mtime {
        let _ = file.set_modified(UNIX_EPOCH + Duration::from_secs(mtime));
    }
    Ok(*blake3::hash(data).as_bytes())
}

/// Blocking writer: appends chunks to the partial file, hashing the whole file.
///
/// If the channel closes before `size` bytes arrive, the sidecar records the
/// synced offset so a later session can resume.
fn write_part(
    part_path: &Path,
    offset: u64,
    size: u64,
    mut meta: PartMeta,
    mut rx: mpsc::Receiver<Bytes>,
) -> std::io::Result<[u8; 32]> {
    let mut file = std::fs::OpenOptions::new()
        .create(true)
        .truncate(false)
        .read(true)
        .write(true)
        .open(part_path)?;
    let mut hasher = blake3::Hasher::new();
    if offset > 0 {
        file.set_len(offset)?;
        let mut prefix = (&mut file).take(offset);
        let mut buf = vec![0u8; CHUNK_SIZE];
        loop {
            let n = prefix.read(&mut buf)?;
            if n == 0 {
                break;
            }
            hasher.update(&buf[..n]);
        }
        file.seek(SeekFrom::Start(offset))?;
    } else {
        file.set_len(0)?;
    }
    // No sidecar until the first checkpoint: tiny files never need one.

    let mut pos = offset;
    let mut last_checkpoint = offset;
    while let Some(chunk) = rx.blocking_recv() {
        file.write_all(&chunk)?;
        hasher.update(&chunk);
        pos += chunk.len() as u64;
        if pos - last_checkpoint >= CHECKPOINT_BYTES {
            file.sync_data()?;
            meta.offset = pos;
            part::write_meta(part_path, &meta)?;
            last_checkpoint = pos;
        }
    }
    if pos == size {
        if let Some(mtime) = meta.mtime {
            let _ = file.set_modified(UNIX_EPOCH + Duration::from_secs(mtime));
        }
        // Small files skip the per-file fsync (ADR 0009): the journal
        // serializes fsyncs, so syncing each one costs more than the copy.
        if size >= SYNC_MIN_BYTES {
            file.sync_all()?;
        }
        Ok(*hasher.finalize().as_bytes())
    } else {
        file.sync_data()?;
        meta.offset = pos;
        part::write_meta(part_path, &meta)?;
        Err(std::io::Error::other("transfer interrupted"))
    }
}

/// Moves a verified partial file to its final name, avoiding collisions.
fn finalize(plan: &Plan, dest: &Path) -> std::io::Result<PathBuf> {
    let parent = plan.final_path.parent().unwrap_or(dest);
    let name = plan
        .final_path
        .file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_default();
    let mut candidate = plan.final_path.clone();
    let mut n = 1;
    while candidate.exists() {
        candidate = parent.join(with_collision_suffix(&name, n));
        n += 1;
    }
    std::fs::rename(&plan.part, &candidate)?;
    let _ = std::fs::remove_file(part::meta_path(&plan.part));
    Ok(candidate)
}

/// Aborts a task when dropped.
struct AbortOnDrop(tokio::task::JoinHandle<()>);

impl Drop for AbortOnDrop {
    fn drop(&mut self) {
        self.0.abort();
    }
}
