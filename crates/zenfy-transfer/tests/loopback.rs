//! Two in-process endpoints over loopback (master spec §11).

#![allow(clippy::pedantic, clippy::unwrap_used)] // test code

use std::net::SocketAddr;
use std::path::Path;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use zenfy_crypto::{Identity, PairingCode};
use zenfy_proto::{DeviceType, cancel_reason};
use zenfy_transfer::{
    Canceller, Delegate, Endpoint, IncomingItem, LocalInfo, OfferDecision, PeerDecision, PeerInfo,
    ReceiveOptions, Role, SendOptions, SessionError, SessionEvent, Tuning, collect_items, receive,
    send, text_item,
};

#[derive(Default)]
struct TestDelegate {
    pair: bool,
    decline: bool,
    reject_code: bool,
    codes: Mutex<Vec<String>>,
    paired: AtomicBool,
    texts: Mutex<Vec<String>>,
    verified: Mutex<Option<bool>>,
    progress_events: AtomicU64,
    /// Fires after this many progress events (~1 MiB each), for cancel/drop tests.
    trigger_at: Option<u64>,
    trigger: Mutex<Option<tokio::sync::oneshot::Sender<()>>>,
    /// Appends to this file when the offer arrives, after the sender sized it.
    grow: Option<std::path::PathBuf>,
}

impl Delegate for TestDelegate {
    async fn on_peer(&self, _role: Role, _peer: &PeerInfo) -> PeerDecision {
        if self.pair {
            PeerDecision::Pair
        } else {
            PeerDecision::Proceed
        }
    }
    async fn confirm_code(&self, _peer: &PeerInfo, code: &PairingCode) -> bool {
        self.codes.lock().unwrap().push(code.digits.clone());
        !self.reject_code
    }
    fn on_paired(&self, _peer: &PeerInfo) {
        self.paired.store(true, Ordering::SeqCst);
    }
    async fn on_offer(
        &self,
        _peer: &PeerInfo,
        items: &[IncomingItem],
        verified: bool,
    ) -> OfferDecision {
        *self.verified.lock().unwrap() = Some(verified);
        if let Some(path) = &self.grow {
            use std::io::Write;
            let mut f = std::fs::OpenOptions::new().append(true).open(path).unwrap();
            f.write_all(b"more").unwrap();
        }
        if self.decline {
            OfferDecision::Decline
        } else {
            OfferDecision::Accept(items.iter().map(|i| i.id).collect())
        }
    }
    fn on_event(&self, event: SessionEvent) {
        match event {
            SessionEvent::TextReceived { text, .. } => self.texts.lock().unwrap().push(text),
            SessionEvent::Progress { .. } => {
                let total = self.progress_events.fetch_add(1, Ordering::Relaxed);
                if let Some(at) = self.trigger_at
                    && total >= at
                    && let Some(tx) = self.trigger.lock().unwrap().take()
                {
                    let _ = tx.send(());
                }
            }
            _ => {}
        }
    }
}

struct Node {
    id: Identity,
    ep: Endpoint,
}

impl Node {
    fn new() -> Self {
        let id = Identity::generate().unwrap();
        let ep = Endpoint::bind(&id, "127.0.0.1:0".parse().unwrap(), &Tuning::default()).unwrap();
        Self { id, ep }
    }
    fn local(&self, name: &str) -> LocalInfo {
        LocalInfo {
            fingerprint: self.id.fingerprint(),
            name: name.into(),
            dtype: DeviceType::Laptop,
        }
    }
    fn addr(&self) -> SocketAddr {
        self.ep.local_addr().unwrap()
    }
}

fn write_file(path: &Path, len: usize, seed: u8) {
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    let data: Vec<u8> = (0..len)
        .map(|i| (i as u8).wrapping_mul(31).wrapping_add(seed))
        .collect();
    std::fs::write(path, data).unwrap();
}

struct Pair {
    tx: Node,
    rx: Node,
    dest: tempfile::TempDir,
    src: tempfile::TempDir,
}

fn setup() -> Pair {
    Pair {
        tx: Node::new(),
        rx: Node::new(),
        dest: tempfile::tempdir().unwrap(),
        src: tempfile::tempdir().unwrap(),
    }
}

type Outcome = Result<zenfy_transfer::SessionOutcome, SessionError>;

async fn run(
    p: &Pair,
    items: Vec<zenfy_transfer::SendItem>,
    sd: Arc<TestDelegate>,
    rd: Arc<TestDelegate>,
    tweak_send: impl FnOnce(&mut SendOptions),
    tweak_recv: impl FnOnce(&mut ReceiveOptions),
) -> (Outcome, Outcome) {
    let mut ropts = ReceiveOptions::new(p.rx.local("Still River"), p.dest.path().to_path_buf());
    tweak_recv(&mut ropts);
    let rx_ep = p.rx.ep.clone();
    let server = tokio::spawn(async move {
        let conn = rx_ep.accept().await.unwrap().establish().await.unwrap();
        receive(&conn, ropts, rd).await
    });
    let conn = p.tx.ep.connect(p.rx.addr(), None).await.unwrap();
    let mut sopts = SendOptions::new(p.tx.local("Quiet Maple"));
    tweak_send(&mut sopts);
    let s = send(&conn, items, sopts, sd).await;
    let r = tokio::time::timeout(Duration::from_secs(30), server)
        .await
        .unwrap()
        .unwrap();
    (s, r)
}

fn same(a: &Path, b: &Path) -> bool {
    std::fs::read(a).unwrap() == std::fs::read(b).unwrap()
}

#[tokio::test]
async fn single_file() {
    let p = setup();
    let src = p.src.path().join("photo.jpg");
    write_file(&src, 3 * 1024 * 1024 + 17, 1);
    let (s, r) = run(
        &p,
        collect_items(&src).unwrap(),
        Default::default(),
        Default::default(),
        |_| {},
        |_| {},
    )
    .await;
    let (s, r) = (s.unwrap(), r.unwrap());
    assert_eq!(s.completed, vec![0]);
    assert_eq!(r.completed, vec![0]);
    assert!(same(&src, &p.dest.path().join("photo.jpg")));
    assert!(!p.dest.path().join("photo.jpg.zenfy-part").exists());
}

#[tokio::test]
async fn nested_folder_and_empty_file() {
    let p = setup();
    let root = p.src.path().join("trip");
    write_file(&root.join("day1/a.bin"), 1000, 2);
    write_file(&root.join("day1/deep/b.bin"), 200_000, 3);
    write_file(&root.join("empty.txt"), 0, 0);
    std::fs::create_dir_all(root.join("nothing")).unwrap();
    let items = collect_items(&root).unwrap();
    let n = items.len();
    let (s, r) = run(
        &p,
        items,
        Default::default(),
        Default::default(),
        |_| {},
        |_| {},
    )
    .await;
    assert_eq!(s.unwrap().completed.len(), n);
    assert_eq!(r.unwrap().completed.len(), n);
    let d = p.dest.path().join("trip");
    assert!(same(
        &root.join("day1/deep/b.bin"),
        &d.join("day1/deep/b.bin")
    ));
    assert_eq!(std::fs::metadata(d.join("empty.txt")).unwrap().len(), 0);
    assert!(d.join("nothing").is_dir());
}

#[tokio::test]
async fn text_is_delivered_inline() {
    let p = setup();
    let rd = Arc::new(TestDelegate::default());
    let (s, r) = run(
        &p,
        vec![text_item("hola 👋".into()).unwrap()],
        Default::default(),
        rd.clone(),
        |_| {},
        |_| {},
    )
    .await;
    assert!(s.is_ok() && r.is_ok());
    assert_eq!(*rd.texts.lock().unwrap(), vec!["hola 👋".to_string()]);
}

#[tokio::test]
async fn many_small_files() {
    let p = setup();
    let root = p.src.path().join("many");
    let count = 1000; // 10k variant lives in the bench harness (release build)
    let path = |i: usize| format!("d{}/f{i}.dat", i % 20);
    for i in 0..count {
        // Mostly batch-sized files, plus the edges of the batch limit.
        let len = match i % 100 {
            0 => 256 * 1024,
            1 => 256 * 1024 + 1,
            2 => 0,
            _ => 4096,
        };
        write_file(&root.join(path(i)), len, (i % 251) as u8);
    }
    let stamp = std::time::UNIX_EPOCH + Duration::from_secs(1_600_000_000);
    std::fs::File::options()
        .write(true)
        .open(root.join(path(5)))
        .unwrap()
        .set_modified(stamp)
        .unwrap();
    let items = collect_items(&root).unwrap();
    let (s, r) = run(
        &p,
        items,
        Default::default(),
        Default::default(),
        |_| {},
        |_| {},
    )
    .await;
    assert_eq!(s.unwrap().completed.len(), count);
    assert_eq!(r.unwrap().completed.len(), count);
    for i in 0..count {
        assert!(
            same(
                &root.join(path(i)),
                &p.dest.path().join("many").join(path(i))
            ),
            "{}",
            path(i)
        );
    }
    let got = std::fs::metadata(p.dest.path().join("many").join(path(5)))
        .unwrap()
        .modified()
        .unwrap();
    assert_eq!(got, stamp);
}

#[tokio::test]
async fn name_collisions_get_suffixes() {
    let p = setup();
    std::fs::write(p.dest.path().join("note.txt"), b"existing").unwrap();
    let src = p.src.path().join("note.txt");
    write_file(&src, 10, 4);
    let (s, _) = run(
        &p,
        collect_items(&src).unwrap(),
        Default::default(),
        Default::default(),
        |_| {},
        |_| {},
    )
    .await;
    s.unwrap();
    assert_eq!(
        std::fs::read(p.dest.path().join("note.txt")).unwrap(),
        b"existing"
    );
    assert!(same(&src, &p.dest.path().join("note (1).txt")));
}

#[tokio::test]
async fn declined_offer() {
    let p = setup();
    let src = p.src.path().join("x.bin");
    write_file(&src, 10, 0);
    let rd = Arc::new(TestDelegate {
        decline: true,
        ..Default::default()
    });
    let (s, r) = run(
        &p,
        collect_items(&src).unwrap(),
        Default::default(),
        rd,
        |_| {},
        |_| {},
    )
    .await;
    assert!(matches!(s, Err(SessionError::Declined)), "{s:?}");
    assert!(matches!(r, Err(SessionError::Declined)), "{r:?}");
    assert!(!p.dest.path().join("x.bin").exists());
}

#[tokio::test]
async fn hash_mismatch_fails_item_and_deletes_partial() {
    let p = setup();
    let src = p.src.path().join("bad.bin");
    write_file(&src, 50_000, 5);
    let (s, r) = run(
        &p,
        collect_items(&src).unwrap(),
        Default::default(),
        Default::default(),
        |o| o.corrupt_hash_for_tests = true,
        |_| {},
    )
    .await;
    let (s, r) = (s.unwrap(), r.unwrap());
    assert_eq!(s.failed, vec![(0, cancel_reason::INTEGRITY)]);
    assert_eq!(r.failed, vec![(0, cancel_reason::INTEGRITY)]);
    assert!(!p.dest.path().join("bad.bin").exists());
    assert!(!p.dest.path().join("bad.bin.zenfy-part").exists());
}

#[tokio::test]
async fn pairing_shows_same_code_and_marks_verified() {
    let p = setup();
    let sd = Arc::new(TestDelegate {
        pair: true,
        ..Default::default()
    });
    let rd = Arc::new(TestDelegate::default());
    let (s, r) = run(
        &p,
        vec![text_item("hi".into()).unwrap()],
        sd.clone(),
        rd.clone(),
        |_| {},
        |_| {},
    )
    .await;
    assert!(s.is_ok() && r.is_ok());
    let (a, b) = (
        sd.codes.lock().unwrap().clone(),
        rd.codes.lock().unwrap().clone(),
    );
    assert_eq!(a.len(), 1);
    assert_eq!(a, b);
    assert!(sd.paired.load(Ordering::SeqCst) && rd.paired.load(Ordering::SeqCst));
    assert_eq!(*rd.verified.lock().unwrap(), Some(true));
}

#[tokio::test]
async fn receiver_can_require_pairing_and_reject_code() {
    let p = setup();
    let sd = Arc::new(TestDelegate::default());
    let rd = Arc::new(TestDelegate {
        pair: true,
        reject_code: true,
        ..Default::default()
    });
    let (s, r) = run(
        &p,
        vec![text_item("hi".into()).unwrap()],
        sd.clone(),
        rd.clone(),
        |_| {},
        |_| {},
    )
    .await;
    assert!(s.is_err() && r.is_err(), "{s:?} {r:?}");
    assert_eq!(
        sd.codes.lock().unwrap().len(),
        1,
        "sender was asked to pair"
    );
    assert!(!rd.paired.load(Ordering::SeqCst));
}

#[tokio::test]
async fn cancel_mid_transfer() {
    let p = setup();
    let src = p.src.path().join("big.bin");
    write_file(&src, 64 * 1024 * 1024, 6);
    let (canceller, rx) = Canceller::new();
    let (trig_tx, trig_rx) = tokio::sync::oneshot::channel();
    let sd = Arc::new(TestDelegate {
        trigger_at: Some(3),
        trigger: Mutex::new(Some(trig_tx)),
        ..Default::default()
    });
    tokio::spawn(async move {
        let _ = trig_rx.await;
        canceller.cancel();
    });
    let (s, r) = run(
        &p,
        collect_items(&src).unwrap(),
        sd,
        Default::default(),
        |o| o.cancel = Some(rx),
        |_| {},
    )
    .await;
    assert!(
        matches!(
            s,
            Err(SessionError::Cancelled {
                reason: cancel_reason::USER,
                by_peer: false
            })
        ),
        "{s:?}"
    );
    // Usually `Cancelled { by_peer: true }`; under load the close frame can be
    // lost and the receiver sees a reset instead. Either way it fails cleanly.
    assert!(r.is_err(), "{r:?}");
    assert!(!p.dest.path().join("big.bin").exists());
}

#[tokio::test]
async fn resume_after_dropped_connection() {
    let p = setup();
    let src = p.src.path().join("movie.bin");
    let size = 160 * 1024 * 1024; // > 2 checkpoints
    write_file(&src, size, 7);

    // First attempt: the sender drops the connection after ~100 MiB.
    let (canceller, rx) = Canceller::new();
    let (trig_tx, trig_rx) = tokio::sync::oneshot::channel();
    let sd = Arc::new(TestDelegate {
        trigger_at: Some(100),
        trigger: Mutex::new(Some(trig_tx)),
        ..Default::default()
    });
    tokio::spawn(async move {
        let _ = trig_rx.await;
        canceller.cancel();
    });
    let (s, _r) = run(
        &p,
        collect_items(&src).unwrap(),
        sd,
        Default::default(),
        |o| o.cancel = Some(rx),
        |_| {},
    )
    .await;
    assert!(s.is_err());
    let part = p.dest.path().join("movie.bin.zenfy-part");
    assert!(part.exists(), "partial file kept for resume");

    // Second attempt resumes and the final file is byte-identical.
    let (s, r) = run(
        &p,
        collect_items(&src).unwrap(),
        Default::default(),
        Default::default(),
        |_| {},
        |_| {},
    )
    .await;
    let (s, r) = (s.unwrap(), r.unwrap());
    assert_eq!(r.completed, vec![0]);
    assert!(
        s.bytes < size as u64,
        "resumed: sent {} of {size} bytes",
        s.bytes
    );
    assert!(same(&src, &p.dest.path().join("movie.bin")));
    assert!(!part.exists());
}

#[tokio::test]
async fn pinned_fingerprint_mismatch_is_refused() {
    let p = setup();
    let wrong = Identity::generate().unwrap().fingerprint();
    let rx_ep = p.rx.ep.clone();
    tokio::spawn(async move {
        if let Some(inc) = rx_ep.accept().await {
            let _ = inc.establish().await;
        }
    });
    let res = p.tx.ep.connect(p.rx.addr(), Some(wrong)).await;
    assert!(res.is_err());
}

#[tokio::test]
async fn pinned_fingerprint_match_connects() {
    let p = setup();
    let rx_ep = p.rx.ep.clone();
    let server = tokio::spawn(async move {
        rx_ep
            .accept()
            .await
            .unwrap()
            .establish()
            .await
            .unwrap()
            .fingerprint
    });
    let conn =
        p.tx.ep
            .connect(p.rx.addr(), Some(p.rx.id.fingerprint()))
            .await
            .unwrap();
    assert_eq!(conn.fingerprint, p.rx.id.fingerprint());
    assert_eq!(server.await.unwrap(), p.tx.id.fingerprint());
}

#[tokio::test]
async fn file_that_grows_after_offer_is_not_delivered() {
    let p = setup();
    let src = p.src.path().join("log.txt");
    write_file(&src, 5000, 4);
    let rd = Arc::new(TestDelegate {
        grow: Some(src.clone()),
        ..Default::default()
    });
    let (s, r) = run(
        &p,
        collect_items(&src).unwrap(),
        Default::default(),
        rd,
        |_| {},
        |_| {},
    )
    .await;
    assert!(s.is_err());
    assert!(r.map_or(true, |o| o.completed.is_empty()));
    assert!(!p.dest.path().join("log.txt").exists());
}

#[tokio::test]
async fn nudges_are_ignored_and_connections_still_work() {
    let p = setup();
    // Both sides poke each other, as nodes do for every discovered peer.
    for _ in 0..3 {
        p.rx.ep.nudge(p.tx.addr());
        p.tx.ep.nudge(p.rx.addr());
    }
    tokio::time::sleep(std::time::Duration::from_millis(50)).await;
    let rx_ep = p.rx.ep.clone();
    let server = tokio::spawn(async move {
        rx_ep
            .accept()
            .await
            .unwrap()
            .establish()
            .await
            .unwrap()
            .fingerprint
    });
    let conn = p.tx.ep.connect(p.rx.addr(), None).await.unwrap();
    assert_eq!(conn.fingerprint, p.rx.id.fingerprint());
    assert_eq!(server.await.unwrap(), p.tx.id.fingerprint());
}
