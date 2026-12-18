//! Two `Node`s over loopback, driven through the public event API.

#![allow(clippy::pedantic, clippy::unwrap_used)] // test code

use std::net::{IpAddr, Ipv4Addr, SocketAddr};
use std::time::Duration;

use tokio::sync::mpsc::UnboundedReceiver;
use zenfy_core::{Config, Event, FailureKind, Node, Target, text_item};

struct TestNode {
    node: Node,
    events: UnboundedReceiver<Event>,
    _data: tempfile::TempDir,
    downloads: tempfile::TempDir,
}

fn start(auto_accept: bool) -> TestNode {
    let data = tempfile::tempdir().unwrap();
    let downloads = tempfile::tempdir().unwrap();
    let mut cfg = Config::new(data.path().into(), downloads.path().into());
    cfg.discovery = false;
    cfg.port = Some(0);
    cfg.bind_ip = IpAddr::V4(Ipv4Addr::LOCALHOST);
    cfg.auto_accept_trusted = auto_accept;
    let (node, events) = Node::start(cfg).unwrap();
    TestNode {
        node,
        events,
        _data: data,
        downloads,
    }
}

fn addr(n: &TestNode) -> SocketAddr {
    SocketAddr::new(IpAddr::V4(Ipv4Addr::LOCALHOST), n.node.port())
}

async fn next(n: &mut TestNode) -> Event {
    loop {
        let ev = tokio::time::timeout(Duration::from_secs(10), n.events.recv())
            .await
            .expect("event in time")
            .expect("open");
        if !matches!(
            ev,
            Event::Progress { .. } | Event::SessionStarted { .. } | Event::ItemCompleted { .. }
        ) {
            return ev;
        }
    }
}

#[tokio::test]
async fn first_contact_pairs_then_trusted_peer_skips_pairing() {
    let mut a = start(false);
    let mut b = start(true);

    a.node
        .send(
            Target::Addr(addr(&b)),
            vec![text_item("first".into()).unwrap()],
        )
        .unwrap();
    // Both sides see the same code.
    let Event::PairingCode {
        session: sa,
        code: ca,
        ..
    } = next(&mut a).await
    else {
        panic!("sender code")
    };
    let Event::PairingCode {
        session: sb,
        code: cb,
        ..
    } = next(&mut b).await
    else {
        panic!("receiver code")
    };
    assert_eq!(ca, cb);
    a.node.confirm_pairing(sa, true).unwrap();
    b.node.confirm_pairing(sb, true).unwrap();
    assert!(matches!(next(&mut a).await, Event::Paired { .. }));
    assert!(matches!(next(&mut b).await, Event::Paired { .. }));
    let Event::IncomingOffer {
        session,
        verified,
        items,
        ..
    } = next(&mut b).await
    else {
        panic!("offer")
    };
    assert!(verified);
    assert_eq!(items.len(), 1);
    b.node.accept(session, None).unwrap();
    assert!(matches!(next(&mut b).await, Event::TextReceived { ref text, .. } if text == "first"));
    assert!(matches!(next(&mut b).await, Event::SessionDone { .. }));
    assert!(matches!(next(&mut a).await, Event::SessionDone { .. }));
    assert_eq!(a.node.trusted().len(), 1);
    assert_eq!(b.node.trusted().len(), 1);

    // Second send: trusted both ways, and B auto-accepts A.
    assert!(b.node.set_auto_accept(a.node.device_id(), true).unwrap());
    a.node
        .send(
            Target::Addr(addr(&b)),
            vec![text_item("second".into()).unwrap()],
        )
        .unwrap();
    assert!(matches!(next(&mut b).await, Event::TextReceived { ref text, .. } if text == "second"));
    assert!(matches!(next(&mut b).await, Event::SessionDone { .. }));
    assert!(matches!(next(&mut a).await, Event::SessionDone { .. }));

    // B is renamed: still trusted (trust follows the key, not the name), no
    // pairing again, and A's trust list shows the new name.
    b.node.set_name("Renamed phone").unwrap();
    a.node
        .send(
            Target::Addr(addr(&b)),
            vec![text_item("third".into()).unwrap()],
        )
        .unwrap();
    assert!(matches!(next(&mut b).await, Event::TextReceived { ref text, .. } if text == "third"));
    assert!(matches!(next(&mut b).await, Event::SessionDone { .. }));
    assert!(matches!(next(&mut a).await, Event::SessionDone { .. }));
    assert_eq!(a.node.trusted()[0].1.name, "Renamed phone");
}

#[tokio::test]
async fn declined_offer_reports_declined() {
    let mut a = start(false);
    let mut b = start(false);
    let src = tempfile::tempdir().unwrap();
    let f = src.path().join("x.txt");
    std::fs::write(&f, b"hello").unwrap();
    // QR target pins the key and skips the code comparison.
    let uri = b.node.pairing_uri(IpAddr::V4(Ipv4Addr::LOCALHOST));
    a.node
        .send(Target::Uri(uri), zenfy_core::collect_items(&f).unwrap())
        .unwrap();
    assert!(matches!(next(&mut a).await, Event::Paired { .. }));
    let Event::IncomingOffer {
        session, verified, ..
    } = next(&mut b).await
    else {
        panic!("offer")
    };
    assert!(!verified, "B never verified A");
    b.node.decline(session).unwrap();
    let ev = next(&mut a).await;
    assert!(
        matches!(
            ev,
            Event::SessionFailed {
                kind: FailureKind::Declined,
                ..
            }
        ),
        "{ev:?}"
    );
    assert!(
        std::fs::read_dir(b.downloads.path())
            .unwrap()
            .next()
            .is_none()
    );
}

#[tokio::test]
async fn rejected_code_fails_and_trusts_nobody() {
    let mut a = start(false);
    let mut b = start(false);
    a.node
        .send(Target::Addr(addr(&b)), vec![text_item("x".into()).unwrap()])
        .unwrap();
    let Event::PairingCode { session: sa, .. } = next(&mut a).await else {
        panic!()
    };
    let Event::PairingCode { session: sb, .. } = next(&mut b).await else {
        panic!()
    };
    a.node.confirm_pairing(sa, true).unwrap();
    b.node.confirm_pairing(sb, false).unwrap();
    assert!(matches!(
        next(&mut a).await,
        Event::SessionFailed {
            kind: FailureKind::PairingFailed,
            ..
        }
    ));
    assert!(a.node.trusted().is_empty() && b.node.trusted().is_empty());
}

#[tokio::test]
async fn file_lands_in_download_dir() {
    let a = start(false);
    let mut b = start(false);
    let src = tempfile::tempdir().unwrap();
    let f = src.path().join("song.flac");
    std::fs::write(&f, vec![7u8; 2_000_000]).unwrap();
    let uri = b.node.pairing_uri(IpAddr::V4(Ipv4Addr::LOCALHOST));
    a.node
        .send(Target::Uri(uri), zenfy_core::collect_items(&f).unwrap())
        .unwrap();
    let Event::IncomingOffer { session, .. } = next(&mut b).await else {
        panic!()
    };
    b.node.accept(session, None).unwrap();
    assert!(matches!(next(&mut b).await, Event::SessionDone { .. }));
    assert_eq!(
        std::fs::read(b.downloads.path().join("song.flac"))
            .unwrap()
            .len(),
        2_000_000
    );
}

/// Skips events until the session ends.
async fn end(n: &mut TestNode) -> Event {
    loop {
        let e = next(n).await;
        if matches!(e, Event::SessionDone { .. } | Event::SessionFailed { .. }) {
            return e;
        }
    }
}

#[tokio::test]
async fn history_settings_and_new_download_dir() {
    let mut a = start(false);
    let mut b = start(false);
    let new_dir = tempfile::tempdir().unwrap();
    b.node.set_download_dir(new_dir.path().into()).unwrap();
    b.node.set_name("Calm Lake").unwrap();
    assert_eq!(b.node.name(), "Calm Lake");
    assert!(b.node.set_name("   ").is_err());
    b.node.set_auto_accept_trusted(true).unwrap();
    assert!(b.node.auto_accept_trusted());

    let src = tempfile::tempdir().unwrap();
    let root = src.path().join("album");
    std::fs::create_dir_all(&root).unwrap();
    std::fs::write(root.join("a.jpg"), vec![1u8; 1000]).unwrap();
    std::fs::write(root.join("b.jpg"), vec![2u8; 2000]).unwrap();
    let uri = b.node.pairing_uri(IpAddr::V4(Ipv4Addr::LOCALHOST));
    a.node
        .send_paths(Target::Uri(uri), vec![root.clone()])
        .unwrap();
    let Event::IncomingOffer { session, .. } = next(&mut b).await else {
        panic!()
    };
    b.node.accept(session, None).unwrap();
    assert!(matches!(end(&mut b).await, Event::SessionDone { .. }));
    assert!(matches!(end(&mut a).await, Event::SessionDone { .. }));
    assert!(new_dir.path().join("album/b.jpg").exists());

    let sent = &a.node.history()[0];
    assert_eq!(sent.direction, zenfy_core::history::Direction::Sent);
    assert_eq!(sent.peer_name, "Calm Lake");
    assert_eq!((sent.item_count, sent.completed, sent.bytes), (2, 2, 3000));
    assert_eq!(sent.roots, vec![root]);
    let got = &b.node.history()[0];
    assert_eq!(got.direction, zenfy_core::history::Direction::Received);
    assert!(
        got.items
            .iter()
            .all(|i| i.path.as_ref().is_some_and(|p| p.exists()))
    );
    assert_eq!(got.failure, None);

    b.node.clear_history().unwrap();
    assert!(b.node.history().is_empty());

    // Settings survive a restart of the store.
    let s = zenfy_core::store::load_settings(b._data.path());
    assert_eq!(s.device_name.as_deref(), Some("Calm Lake"));
    assert_eq!(s.download_dir.as_deref(), Some(new_dir.path()));
    assert_eq!(s.auto_accept_trusted, Some(true));
}

#[tokio::test]
async fn declined_transfer_is_in_history_as_declined() {
    let mut a = start(false);
    let mut b = start(false);
    let uri = b.node.pairing_uri(IpAddr::V4(Ipv4Addr::LOCALHOST));
    a.node
        .send(Target::Uri(uri), vec![text_item("no".into()).unwrap()])
        .unwrap();
    let Event::IncomingOffer { session, .. } = next(&mut b).await else {
        panic!()
    };
    b.node.decline(session).unwrap();
    assert!(matches!(end(&mut a).await, Event::SessionFailed { .. }));
    let _ = end(&mut b).await;
    assert_eq!(a.node.history()[0].failure.as_deref(), Some("declined"));
}
