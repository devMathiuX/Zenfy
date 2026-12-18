//! Live discovery between two in-process nodes. Needs working multicast on the
//! host, which CI runners do not guarantee, so it is ignored by default:
//! `cargo test -p zenfy-discovery -- --ignored`.

#![allow(clippy::unwrap_used)]

use std::sync::Arc;
use std::time::Duration;

use zenfy_crypto::Identity;
use zenfy_discovery::{Announcement, Discovery, DiscoveryEvent, Options, Source};
use zenfy_proto::DeviceType;

async fn sees(source_opts: Options, want: Source) {
    let a = Arc::new(Identity::generate().unwrap());
    let b = Arc::new(Identity::generate().unwrap());
    let ann = |name: &str, port| Announcement {
        name: name.into(),
        dtype: DeviceType::Laptop,
        port,
    };
    let (_da, _ra) = Discovery::start(a.clone(), &ann("Quiet Maple", 40001), &source_opts).unwrap();
    let (_db, mut rb) = Discovery::start(b, &ann("Still River", 40002), &source_opts).unwrap();
    let found = tokio::time::timeout(Duration::from_secs(5), async {
        while let Some(ev) = rb.recv().await {
            if let DiscoveryEvent::Found(p) = ev
                && p.id == a.device_id()
                && p.source == want
            {
                return p;
            }
        }
        panic!("channel closed");
    })
    .await
    .expect("peer found within 5 s");
    assert_eq!(found.name, "Quiet Maple");
    assert_eq!(found.addrs[0].port(), 40001);
}

#[tokio::test]
#[ignore = "needs multicast on the host"]
async fn mdns_finds_peer() {
    sees(
        Options {
            mdns: true,
            mdns_announce: true,
            beacon: false,
        },
        Source::Mdns,
    )
    .await;
}

#[tokio::test]
#[ignore = "needs multicast on the host"]
async fn beacon_finds_peer() {
    sees(
        Options {
            mdns: false,
            mdns_announce: true,
            beacon: true,
        },
        Source::Beacon,
    )
    .await;
}
