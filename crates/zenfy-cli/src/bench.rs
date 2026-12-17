//! `zenfy bench`: two in-process nodes over loopback.
//!
//! Loopback measures Zenfy's own overhead (CPU, hashing, disk), not a real
//! network. LAN numbers against an iperf3 baseline need two machines.

use std::net::{IpAddr, Ipv4Addr};
use std::time::{Duration, Instant};

use zenfy_core::{Config, Event, Node, Target, Tuning, collect_items};

pub(crate) async fn run(
    total: u64,
    files: usize,
    bbr: bool,
    parallel: usize,
) -> Result<(), String> {
    let files = files.max(1);
    let tmp = std::env::temp_dir().join(format!("zenfy-bench-{}", std::process::id()));
    let src = tmp.join("src/bench");
    std::fs::create_dir_all(&src).map_err(|e| e.to_string())?;
    let per_file = total / files as u64;
    eprintln!("Preparing {files} file(s) of {per_file} bytes…");
    let chunk: Vec<u8> = (0..1 << 20)
        .map(|i: u32| (i.wrapping_mul(2_654_435_761) >> 24) as u8)
        .collect();
    for i in 0..files {
        let dir = src.join(format!("d{}", i / 1000));
        std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
        let mut f = std::fs::File::create(dir.join(format!("f{i}"))).map_err(|e| e.to_string())?;
        let mut left = per_file;
        while left > 0 {
            let n = usize::try_from(left.min(chunk.len() as u64)).unwrap_or(chunk.len());
            std::io::Write::write_all(&mut f, &chunk[..n]).map_err(|e| e.to_string())?;
            left -= n as u64;
        }
    }

    let node = |name: &str| {
        let mut cfg = Config::new(
            tmp.join(format!("{name}-data")),
            tmp.join(format!("{name}-dl")),
        );
        cfg.discovery = false;
        cfg.port = Some(0);
        cfg.bind_ip = IpAddr::V4(Ipv4Addr::LOCALHOST);
        cfg.parallel = parallel;
        cfg.tuning = Tuning {
            bbr,
            ..Tuning::default()
        };
        Node::start(cfg).map_err(|e| e.to_string())
    };
    let (a, mut ae) = node("a")?;
    let (b, mut be) = node("b")?;
    let items = collect_items(&src).map_err(|e| e.to_string())?;
    let uri = b.pairing_uri(IpAddr::V4(Ipv4Addr::LOCALHOST));

    let started = Instant::now();
    a.send(Target::Uri(uri), items).map_err(|e| e.to_string())?;
    let b2 = b.clone();
    tokio::spawn(async move {
        while let Some(ev) = be.recv().await {
            match ev {
                Event::IncomingOffer { session, .. } => {
                    let _ = b2.accept(session, None);
                }
                Event::SessionFailed { error, .. } => eprintln!("receiver: {error}"),
                _ => {}
            }
        }
    });
    let result = loop {
        match tokio::time::timeout(Duration::from_secs(600), ae.recv()).await {
            Ok(Some(Event::SessionDone { outcome, .. })) => break Ok(outcome),
            Ok(Some(Event::SessionFailed { error, .. })) => break Err(error),
            Ok(Some(_)) => {}
            _ => break Err("timed out".into()),
        }
    };
    let secs = started.elapsed().as_secs_f64();
    a.shutdown().await;
    b.shutdown().await;
    let _ = std::fs::remove_dir_all(&tmp);
    let outcome = result?;
    #[allow(clippy::cast_precision_loss)]
    let mbps = outcome.bytes as f64 / secs / 1_048_576.0;
    println!(
        "{} files, {} bytes in {secs:.2} s: {mbps:.0} MiB/s ({:.2} Gbit/s), {} failed",
        outcome.completed.len(),
        outcome.bytes,
        mbps * 8.0 * 1.048_576 / 1000.0,
        outcome.failed.len()
    );
    Ok(())
}
