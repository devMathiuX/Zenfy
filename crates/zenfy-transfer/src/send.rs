//! Sender side of a session.

use std::collections::{HashMap, HashSet};
use std::io::Read;
use std::path::PathBuf;
use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::Duration;

use bytes::Bytes;
use tokio::sync::{Semaphore, mpsc, watch};
use tokio::task::JoinSet;
use zenfy_proto::{
    BATCH_MAX_FILE, BATCH_STREAM_ID, ItemDone, ItemKind, Message, Offer, OfferItem, SessionDone,
    StreamHeader, cancel_reason, cap,
};

use crate::control::{read_msg, spawn_reader, spawn_writer, write_msg};
use crate::endpoint::PeerConnection;
use crate::items::{SendItem, SendSource};
use crate::session::{
    Delegate, LocalInfo, PeerDecision, Role, SessionError, SessionEvent, SessionOutcome, cancelled,
    close_with, pair_as_initiator, peer_from_hello,
};
use crate::{CHUNK_SIZE, DEFAULT_PARALLEL_STREAMS};

/// Most files on one batch stream.
const BATCH_FILES: usize = 256;
/// Most bytes on one batch stream.
const BATCH_BYTES: u64 = 8 << 20;

/// Options for [`send`].
#[derive(Debug, Clone)]
pub struct SendOptions {
    /// Our identity.
    pub local: LocalInfo,
    /// Data streams in flight (default 8).
    pub parallel: usize,
    /// How long to wait for the receiver to answer the offer.
    pub answer_timeout: Duration,
    /// Optional cancellation (see [`crate::Canceller`]).
    pub cancel: Option<watch::Receiver<Option<u16>>>,
    /// Test hook: send a wrong hash in every `ItemDone`.
    #[doc(hidden)]
    pub corrupt_hash_for_tests: bool,
}

impl SendOptions {
    /// Default options for the given identity.
    #[must_use]
    pub fn new(local: LocalInfo) -> Self {
        Self {
            local,
            parallel: DEFAULT_PARALLEL_STREAMS,
            answer_timeout: Duration::from_secs(120),
            cancel: None,
            corrupt_hash_for_tests: false,
        }
    }
}

/// Sends `items` to the peer on `conn`.
///
/// # Errors
/// Returns why the session ended early: declined, cancelled, pairing failure,
/// protocol violation, lost connection or local I/O error.
pub async fn send<D: Delegate>(
    conn: &PeerConnection,
    items: Vec<SendItem>,
    mut opts: SendOptions,
    delegate: Arc<D>,
) -> Result<SessionOutcome, SessionError> {
    let mut cancel = opts.cancel.take();
    let work = run(conn, items, &opts, delegate);
    let result = match cancel.as_mut() {
        Some(rx) => tokio::select! {
            r = work => r,
            reason = cancelled(rx) => Err(SessionError::Cancelled { reason, by_peer: false }),
        },
        None => work.await,
    };
    if let Err(e) = &result {
        close_with(&conn.conn, close_code(e));
    }
    result
}

pub(crate) fn close_code(e: &SessionError) -> u16 {
    match e {
        SessionError::Cancelled {
            reason,
            by_peer: false,
        } => *reason,
        SessionError::PairingFailed => cancel_reason::PAIRING_FAILED,
        SessionError::Io(_) => cancel_reason::IO,
        SessionError::Timeout => cancel_reason::TIMEOUT,
        SessionError::Declined => cancel_reason::DECLINED,
        _ => cancel_reason::PROTOCOL,
    }
}

#[allow(clippy::too_many_lines)] // one linear protocol flow; splitting hurts readability
async fn run<D: Delegate>(
    pc: &PeerConnection,
    items: Vec<SendItem>,
    opts: &SendOptions,
    delegate: Arc<D>,
) -> Result<SessionOutcome, SessionError> {
    let conn = &pc.conn;
    let (mut send, mut recv) = conn.open_bi().await?;
    write_msg(&mut send, &opts.local.to_hello(false)).await?;
    let Message::Hello(hello) = read_msg(&mut recv).await? else {
        return Err(SessionError::Protocol("expected Hello".into()));
    };
    let peer = peer_from_hello(&hello, pc.fingerprint, pc.addr)?;

    match delegate.on_peer(Role::Sender, &peer).await {
        PeerDecision::Reject(reason) => {
            return Err(SessionError::Cancelled {
                reason,
                by_peer: false,
            });
        }
        PeerDecision::Pair => {
            pair_as_initiator(
                &mut send,
                &mut recv,
                opts.local.fingerprint,
                &peer,
                &*delegate,
            )
            .await?;
        }
        PeerDecision::Proceed if hello.pair_required => {
            pair_as_initiator(
                &mut send,
                &mut recv,
                opts.local.fingerprint,
                &peer,
                &*delegate,
            )
            .await?;
        }
        PeerDecision::Proceed => {}
    }

    // Offer.
    let session_id: [u8; 16] =
        zenfy_crypto::random_bytes().map_err(|e| SessionError::Protocol(e.to_string()))?;
    let mut sources: HashMap<u32, (PathBuf, u64)> = HashMap::new();
    let mut offer_items = Vec::with_capacity(items.len());
    for (i, item) in items.into_iter().enumerate() {
        let id = u32::try_from(i).map_err(|_| SessionError::Protocol("too many items".into()))?;
        let (kind, text) = match item.source {
            SendSource::File(path) => {
                sources.insert(id, (path, item.size));
                (ItemKind::File, None)
            }
            SendSource::Dir => (ItemKind::Dir, None),
            SendSource::Text(t) => (ItemKind::Text, Some(t)),
        };
        offer_items.push(OfferItem {
            id,
            rel_path: item.rel_path,
            size: item.size,
            mtime: item.mtime,
            mime: None,
            kind,
            text,
            ext: vec![],
        });
    }
    let total_items = offer_items.len();
    write_msg(
        &mut send,
        &Message::Offer(Offer {
            session_id,
            items: offer_items,
            ext: vec![],
        }),
    )
    .await?;

    let answer = match tokio::time::timeout(opts.answer_timeout, read_msg(&mut recv)).await {
        Err(_) => return Err(SessionError::Timeout),
        Ok(r) => r?,
    };
    let answer = match answer {
        Message::Answer(a) if a.session_id == session_id => a,
        Message::Cancel(c) => {
            return Err(SessionError::Cancelled {
                reason: c.reason,
                by_peer: true,
            });
        }
        _ => return Err(SessionError::Protocol("expected Answer".into())),
    };
    if answer.accepted.is_empty() {
        conn.close(0u32.into(), b"declined");
        return Err(SessionError::Declined);
    }
    let accepted: HashSet<u32> = answer.accepted.iter().copied().collect();
    if accepted.len() != answer.accepted.len()
        || accepted.iter().any(|id| (*id as usize) >= total_items)
    {
        return Err(SessionError::Protocol("answer names unknown items".into()));
    }
    let resume: HashMap<u32, u64> = answer.resume.iter().copied().collect();

    // Data.
    let (writer, writer_task) = spawn_writer(send);
    let (mut control, reader_task) = spawn_reader(recv);
    let _abort_reader = AbortOnDrop(reader_task);
    let sem = Arc::new(Semaphore::new(opts.parallel.max(1)));
    let bytes = Arc::new(AtomicU64::new(0));
    let mut data: JoinSet<Result<(), SessionError>> = JoinSet::new();
    let batching = peer.caps.contains(&cap::BATCH);
    let mut small: Vec<(u32, PathBuf, u64)> = Vec::new();
    for (&id, (path, size)) in &sources {
        if !accepted.contains(&id) {
            continue;
        }
        let offset = resume.get(&id).copied().unwrap_or(0);
        if offset > *size {
            return Err(SessionError::Protocol(
                "resume offset beyond file size".into(),
            ));
        }
        if batching && offset == 0 && *size <= BATCH_MAX_FILE {
            small.push((id, path.clone(), *size));
            continue;
        }
        let (conn, sem, writer, delegate, bytes) = (
            conn.clone(),
            sem.clone(),
            writer.clone(),
            delegate.clone(),
            bytes.clone(),
        );
        let (path, size, corrupt) = (path.clone(), *size, opts.corrupt_hash_for_tests);
        data.spawn(async move {
            let _permit = sem
                .acquire_owned()
                .await
                .map_err(|_| SessionError::Protocol("closed".into()))?;
            let mut hash = send_file(&conn, id, path, offset, size, &*delegate, &bytes).await?;
            if corrupt {
                hash[0] ^= 0xff;
            }
            writer
                .send(Message::ItemDone(ItemDone {
                    item_id: id,
                    blake3: hash,
                    ext: vec![],
                }))
                .await
                .map_err(|_| SessionError::Stream("control writer closed".into()))
        });
    }

    for batch in batches(small) {
        let (conn, sem, writer, delegate, bytes) = (
            conn.clone(),
            sem.clone(),
            writer.clone(),
            delegate.clone(),
            bytes.clone(),
        );
        let corrupt = opts.corrupt_hash_for_tests;
        data.spawn(async move {
            let _permit = sem
                .acquire_owned()
                .await
                .map_err(|_| SessionError::Protocol("closed".into()))?;
            send_batch(&conn, batch, &writer, &*delegate, &bytes, corrupt).await
        });
    }

    let mut completed = Vec::new();
    let mut failed = Vec::new();
    while completed.len() + failed.len() < accepted.len() {
        tokio::select! {
            msg = control.recv() => match msg.ok_or_else(|| SessionError::Stream("control stream closed".into()))?? {
                Message::ItemAck(ack) if accepted.contains(&ack.item_id) => {
                    if ack.ok {
                        completed.push(ack.item_id);
                        delegate.on_event(SessionEvent::ItemCompleted { item_id: ack.item_id, path: None });
                    } else {
                        let reason = ack.error.unwrap_or(cancel_reason::IO);
                        failed.push((ack.item_id, reason));
                        delegate.on_event(SessionEvent::ItemFailed { item_id: ack.item_id, reason });
                    }
                }
                Message::Cancel(c) => return Err(SessionError::Cancelled { reason: c.reason, by_peer: true }),
                _ => return Err(SessionError::Protocol("unexpected message".into())),
            },
            Some(joined) = data.join_next(), if !data.is_empty() => {
                joined.map_err(|e| SessionError::Stream(e.to_string()))??;
            }
        }
    }
    writer
        .send(Message::SessionDone(SessionDone { ext: vec![] }))
        .await
        .map_err(|_| SessionError::Stream("control writer closed".into()))?;
    drop(writer);
    writer_task
        .await
        .map_err(|e| SessionError::Stream(e.to_string()))??;
    // The receiver closes the connection once it has read SessionDone.
    let _ = tokio::time::timeout(Duration::from_secs(10), conn.closed()).await;
    Ok(SessionOutcome {
        peer,
        completed,
        failed,
        bytes: bytes.load(Ordering::Relaxed),
    })
}

/// Streams one file from `offset`, hashing the whole file. Returns its BLAKE3.
async fn send_file<D: Delegate>(
    conn: &quinn::Connection,
    item_id: u32,
    path: PathBuf,
    offset: u64,
    size: u64,
    delegate: &D,
    bytes: &AtomicU64,
) -> Result<[u8; 32], SessionError> {
    let mut stream = conn.open_uni().await?;
    stream
        .write_all(&StreamHeader { item_id, offset }.encode())
        .await
        .map_err(|e| SessionError::Stream(e.to_string()))?;

    let (tx, mut rx) = mpsc::channel::<Bytes>(4);
    let reader = tokio::task::spawn_blocking(move || -> std::io::Result<[u8; 32]> {
        let mut file = std::fs::File::open(&path)?;
        let mut hasher = blake3::Hasher::new();
        let mut pos: u64 = 0;
        loop {
            // Size the buffer to what is left (plus one byte to detect growth),
            // so small files don't pay for a 1 MiB allocation.
            let want = usize::try_from(size.saturating_sub(pos).saturating_add(1))
                .unwrap_or(CHUNK_SIZE)
                .min(CHUNK_SIZE);
            let mut buf = vec![0u8; want];
            let n = file.read(&mut buf)?;
            if n == 0 {
                break;
            }
            buf.truncate(n);
            hasher.update(&buf);
            let end = pos + n as u64;
            if end > offset {
                let skip = usize::try_from(offset.saturating_sub(pos)).unwrap_or(0);
                let chunk = Bytes::from(buf).slice(skip..);
                if tx.blocking_send(chunk).is_err() {
                    return Err(std::io::Error::other("stream closed"));
                }
            }
            pos = end;
            if pos > size {
                break;
            }
        }
        if pos != size {
            return Err(std::io::Error::other(
                "file changed size since it was offered",
            ));
        }
        Ok(*hasher.finalize().as_bytes())
    });

    let mut done = offset;
    while let Some(chunk) = rx.recv().await {
        let n = chunk.len() as u64;
        stream
            .write_chunk(chunk)
            .await
            .map_err(|e| SessionError::Stream(e.to_string()))?;
        done += n;
        bytes.fetch_add(n, Ordering::Relaxed);
        delegate.on_event(SessionEvent::Progress {
            item_id,
            done,
            total: size,
        });
    }
    let hash = reader
        .await
        .map_err(|e| SessionError::Stream(e.to_string()))??;
    stream
        .finish()
        .map_err(|e| SessionError::Stream(e.to_string()))?;
    Ok(hash)
}

/// Splits small files into batches of at most [`BATCH_FILES`] files or
/// [`BATCH_BYTES`] bytes, keeping the offer order.
fn batches(mut files: Vec<(u32, PathBuf, u64)>) -> Vec<Vec<(u32, PathBuf, u64)>> {
    files.sort_by_key(|f| f.0);
    let mut out = Vec::new();
    let mut cur = Vec::new();
    let mut cur_bytes = 0;
    for f in files {
        if !cur.is_empty() && (cur.len() >= BATCH_FILES || cur_bytes + f.2 > BATCH_BYTES) {
            out.push(std::mem::take(&mut cur));
            cur_bytes = 0;
        }
        cur_bytes += f.2;
        cur.push(f);
    }
    if !cur.is_empty() {
        out.push(cur);
    }
    out
}

/// Sends several small files on one stream (PROTOCOL.md §7.1), with an
/// `ItemDone` after each one.
async fn send_batch<D: Delegate>(
    conn: &quinn::Connection,
    files: Vec<(u32, PathBuf, u64)>,
    writer: &mpsc::Sender<Message>,
    delegate: &D,
    bytes: &AtomicU64,
    corrupt: bool,
) -> Result<(), SessionError> {
    let mut stream = conn.open_uni().await?;
    let header = StreamHeader {
        item_id: BATCH_STREAM_ID,
        offset: files.len() as u64,
    };
    stream
        .write_all(&header.encode())
        .await
        .map_err(|e| SessionError::Stream(e.to_string()))?;

    let (tx, mut rx) = mpsc::channel::<(u32, Bytes, [u8; 32])>(16);
    let reader = tokio::task::spawn_blocking(move || -> std::io::Result<()> {
        for (id, path, size) in files {
            let data = read_exact_size(&path, size)?;
            let hash = *blake3::hash(&data).as_bytes();
            if tx.blocking_send((id, Bytes::from(data), hash)).is_err() {
                return Err(std::io::Error::other("stream closed"));
            }
        }
        Ok(())
    });

    while let Some((item_id, data, mut hash)) = rx.recv().await {
        let n = data.len() as u64;
        stream
            .write_all(&StreamHeader { item_id, offset: n }.encode())
            .await
            .map_err(|e| SessionError::Stream(e.to_string()))?;
        stream
            .write_chunk(data)
            .await
            .map_err(|e| SessionError::Stream(e.to_string()))?;
        bytes.fetch_add(n, Ordering::Relaxed);
        delegate.on_event(SessionEvent::Progress {
            item_id,
            done: n,
            total: n,
        });
        if corrupt {
            hash[0] ^= 0xff;
        }
        writer
            .send(Message::ItemDone(ItemDone {
                item_id,
                blake3: hash,
                ext: vec![],
            }))
            .await
            .map_err(|_| SessionError::Stream("control writer closed".into()))?;
    }
    reader
        .await
        .map_err(|e| SessionError::Stream(e.to_string()))??;
    stream
        .finish()
        .map_err(|e| SessionError::Stream(e.to_string()))?;
    Ok(())
}

/// Reads a whole file that must still be exactly `size` bytes long.
fn read_exact_size(path: &std::path::Path, size: u64) -> std::io::Result<Vec<u8>> {
    let file = std::fs::File::open(path)?;
    let cap = usize::try_from(size).map_err(std::io::Error::other)?;
    let mut data = Vec::with_capacity(cap + 1);
    file.take(size + 1).read_to_end(&mut data)?;
    if data.len() != cap {
        return Err(std::io::Error::other(
            "file changed size since it was offered",
        ));
    }
    Ok(data)
}

/// Aborts a task when dropped.
struct AbortOnDrop(tokio::task::JoinHandle<()>);

impl Drop for AbortOnDrop {
    fn drop(&mut self) {
        self.0.abort();
    }
}
