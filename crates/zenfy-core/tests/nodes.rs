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
