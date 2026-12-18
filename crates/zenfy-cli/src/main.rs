//! `zenfy` command-line tool.

#![forbid(unsafe_code)]

mod bench;
mod paths;

use std::io::{IsTerminal, Read};
use std::net::{IpAddr, SocketAddr};
use std::path::PathBuf;
use std::time::{Duration, Instant};

use clap::{Parser, Subcommand};
use tokio::io::{AsyncBufReadExt, BufReader};
use tokio::sync::mpsc::UnboundedReceiver;
use zenfy_core::{
    Config, DeviceId, Event, Node, PairingUri, SendItem, Target, collect_items, text_item,
};

/// Send files. Stay zen.
#[derive(Parser)]
#[command(name = "zenfy", version, about)]
struct Cli {
    /// Where the identity and trusted devices are stored.
    #[arg(long, global = true, env = "ZENFY_DATA_DIR")]
    data_dir: Option<PathBuf>,
    /// This device's name.
    #[arg(long, global = true)]
    name: Option<String>,
    /// QUIC port (default 52790, or a free port if busy).
    #[arg(long, global = true)]
    port: Option<u16>,
    #[command(subcommand)]
    cmd: Cmd,
}

#[derive(Subcommand)]
enum Cmd {
    /// Wait for incoming transfers.
    Receive {
        /// Folder to save into (default: ~/Downloads/Zenfy).
        #[arg(long)]
        dir: Option<PathBuf>,
        /// Accept offers from trusted devices marked auto-accept without asking.
        #[arg(long)]
        auto_accept_trusted: bool,
        /// Accept every offer and confirm every code without asking (testing only).
        #[arg(long, hide = true)]
        yes: bool,
        /// Exit after one session.
        #[arg(long)]
        once: bool,
    },
    /// Send files, a folder, text, or stdin (`-`).
    Send {
        /// Files or folders to send; `-` reads stdin.
        paths: Vec<PathBuf>,
        /// Device name, device ID, IP:PORT or zenfy:// URI. Default: the only device nearby.
        #[arg(long)]
        to: Option<String>,
        /// Send this text.
        #[arg(long)]
        text: Option<String>,
        /// Skip the code comparison on first contact (the receiver sees "Unverified device").
        #[arg(long)]
        no_verify: bool,
        /// Confirm the pairing code without asking (testing only).
        #[arg(long, hide = true)]
        yes: bool,
    },
    /// List devices nearby.
    Peers {
        /// Seconds to listen.
        #[arg(long, default_value_t = 3)]
        wait: u64,
        /// Print devices as they appear and leave, and search again every
        /// 10 s like the app does, until `--wait` runs out.
        #[arg(long)]
        watch: bool,
    },
    /// Show this device's identity and QR pairing URI.
    Id,
    /// Manage trusted devices.
    Trust {
        #[command(subcommand)]
        cmd: TrustCmd,
    },
    /// Measure throughput between two in-process nodes over loopback.
    Bench {
        /// Total size, e.g. 1G, 500M.
        #[arg(long, default_value = "1G")]
        size: String,
        /// Number of files the size is split into.
        #[arg(long, default_value_t = 1)]
        files: usize,
        /// Use BBR congestion control.
        #[arg(long)]
        bbr: bool,
        /// Parallel data streams.
        #[arg(long, default_value_t = 8)]
        parallel: usize,
    },
}

#[derive(Subcommand)]
enum TrustCmd {
    /// List trusted devices.
    List,
    /// Forget a trusted device.
    Remove {
        /// Device ID.
        id: String,
    },
    /// Auto-accept offers from a trusted device.
    AutoAccept {
        /// Device ID.
        id: String,
        /// on or off.
        #[arg(value_parser = ["on", "off"])]
        state: String,
    },
}

fn main() -> std::process::ExitCode {
    tracing_subscriber::fmt()
        .with_env_filter(
            tracing_subscriber::EnvFilter::try_from_env("ZENFY_LOG")
                .unwrap_or_else(|_| "warn".into()),
        )
        .with_writer(std::io::stderr)
        .init();
    let cli = Cli::parse();
    let rt = match tokio::runtime::Builder::new_multi_thread()
        .enable_all()
        .build()
    {
        Ok(rt) => rt,
        Err(e) => {
            eprintln!("Could not start: {e}");
            return std::process::ExitCode::FAILURE;
        }
    };
    match rt.block_on(run(cli)) {
        Ok(()) => std::process::ExitCode::SUCCESS,
        Err(e) => {
            eprintln!("{e}");
            std::process::ExitCode::FAILURE
        }
    }
}

type Res<T = ()> = Result<T, String>;

fn config(cli: &Cli, download_dir: Option<PathBuf>, discovery: bool) -> Config {
    let mut cfg = Config::new(
        cli.data_dir.clone().unwrap_or_else(paths::data_dir),
        download_dir.unwrap_or_else(paths::download_dir),
    );
    cfg.device_name.clone_from(&cli.name);
    cfg.port = cli.port;
    cfg.discovery = discovery;
    cfg.dtype = zenfy_core::DeviceType::Desktop;
    cfg
}

async fn run(cli: Cli) -> Res {
    match &cli.cmd {
        Cmd::Receive {
            dir,
            auto_accept_trusted,
            yes,
            once,
        } => {
            let mut cfg = config(&cli, dir.clone(), true);
            cfg.auto_accept_trusted = *auto_accept_trusted;
            let (node, events) = Node::start(cfg).map_err(|e| e.to_string())?;
            receive(&node, events, *yes, *once).await
        }
        Cmd::Send {
            paths,
            to,
            text,
            no_verify,
            yes,
        } => {
            let mut cfg = config(&cli, None, true);
            cfg.verify_new_peers = !no_verify;
            let items = build_items(paths, text.as_deref())?;
            let (node, events) = Node::start(cfg).map_err(|e| e.to_string())?;
            send(&node, events, to.as_deref(), items, *yes).await
        }
        Cmd::Peers { wait, watch } => {
            let (node, events) =
                Node::start(config(&cli, None, true)).map_err(|e| e.to_string())?;
            if *watch {
                watch_peers(&node, events, Duration::from_secs(*wait)).await;
                node.shutdown().await;
                return Ok(());
            }
            tokio::time::sleep(Duration::from_secs(*wait)).await;
            let peers = node.peers();
            if peers.is_empty() {
                println!("No devices found. Both devices must be on the same Wi-Fi.");
            }
            for p in peers {
                let addrs: Vec<String> = p.addrs.iter().map(ToString::to_string).collect();
                println!("{:<24} {}  {}", p.name, p.id, addrs.join(", "));
            }
            node.shutdown().await;
            Ok(())
        }
        Cmd::Id => {
            let (node, _events) =
                Node::start(config(&cli, None, false)).map_err(|e| e.to_string())?;
            println!("Name:        {}", node.name());
            println!("Device ID:   {}", node.device_id());
            println!("Fingerprint: {}", node.fingerprint());
            println!("Port:        {}", node.port());
            for ip in zenfy_core::local_ips() {
                println!("Pair:        {}", node.pairing_uri(ip));
            }
            node.shutdown().await;
            Ok(())
        }
        Cmd::Trust { cmd } => {
            let (node, _events) =
                Node::start(config(&cli, None, false)).map_err(|e| e.to_string())?;
            let r = trust(&node, cmd);
            node.shutdown().await;
            r
        }
        Cmd::Bench {
            size,
            files,
            bbr,
            parallel,
        } => bench::run(parse_size(size)?, *files, *bbr, *parallel).await,
    }
}

fn trust(node: &Node, cmd: &TrustCmd) -> Res {
    match cmd {
        TrustCmd::List => {
            let list = node.trusted();
            if list.is_empty() {
                println!("No trusted devices yet.");
            }
            for (id, p) in list {
                println!(
                    "{:<24} {id}{}",
                    p.name,
                    if p.auto_accept { "  (auto-accept)" } else { "" }
                );
            }
            Ok(())
        }
        TrustCmd::Remove { id } => {
            let id: DeviceId = id.parse().map_err(|e| format!("Not a device ID: {e}"))?;
            if node.untrust(id).map_err(|e| e.to_string())? {
                println!("Removed.");
            } else {
                println!("That device was not trusted.");
            }
            Ok(())
        }
        TrustCmd::AutoAccept { id, state } => {
            let id: DeviceId = id.parse().map_err(|e| format!("Not a device ID: {e}"))?;
            if node
                .set_auto_accept(id, state == "on")
                .map_err(|e| e.to_string())?
            {
                println!("Auto-accept {state}.");
                Ok(())
            } else {
                Err("That device is not trusted. Pair with it first.".into())
            }
        }
    }
}

fn parse_size(s: &str) -> Res<u64> {
    let s = s.trim();
    let (num, mult) = match s.chars().last().map(|c| c.to_ascii_uppercase()) {
        Some('K') => (&s[..s.len() - 1], 1u64 << 10),
        Some('M') => (&s[..s.len() - 1], 1 << 20),
        Some('G') => (&s[..s.len() - 1], 1 << 30),
        _ => (s, 1),
    };
    num.parse::<u64>()
        .map(|n| n * mult)
        .map_err(|_| format!("Not a size: {s}"))
}

fn build_items(paths: &[PathBuf], text: Option<&str>) -> Res<Vec<SendItem>> {
    let mut items = Vec::new();
    if let Some(t) = text {
        items.push(text_item(t.to_owned()).map_err(|e| e.to_string())?);
    }
    for p in paths {
        if p.as_os_str() == "-" {
            let mut buf = String::new();
            std::io::stdin()
                .read_to_string(&mut buf)
                .map_err(|e| format!("Could not read stdin: {e}"))?;
            items.push(text_item(buf).map_err(|e| e.to_string())?);
        } else {
            let found = collect_items(p).map_err(|e| format!("Can't read {}: {e}", p.display()))?;
            items.extend(found);
        }
    }
    if items.is_empty() {
        return Err("Nothing to send. Give a file, a folder, --text, or - for stdin.".into());
    }
    Ok(items)
}

async fn resolve_target(node: &Node, to: Option<&str>) -> Res<Target> {
    if let Some(to) = to {
        if let Ok(uri) = to.parse::<PairingUri>() {
            return Ok(Target::Uri(uri));
        }
        if let Ok(addr) = to.parse::<SocketAddr>() {
            return Ok(Target::Addr(addr));
        }
        if let Ok(ip) = to.parse::<IpAddr>() {
            return Ok(Target::Addr(SocketAddr::new(
                ip,
                zenfy_core::DEFAULT_QUIC_PORT,
            )));
        }
    }
    // Look for the device on the network (up to 3 s).
    let deadline = Instant::now() + Duration::from_secs(3);
    loop {
        let peers = node.peers();
        let matches: Vec<_> = match to {
            Some(q) => {
                let q = q.to_lowercase();
                peers
                    .iter()
                    .filter(|p| p.name.to_lowercase() == q || p.id.to_string().starts_with(&q))
                    .collect()
            }
            None => peers.iter().collect(),
        };
        if matches.len() == 1 {
            return Ok(Target::Peer(matches[0].id));
        }
        if Instant::now() >= deadline {
            if matches.is_empty() {
                return Err("Can't find that device. Both devices must be on the same Wi-Fi. Try --to IP:PORT.".into());
            }
            let names: Vec<String> = matches
                .iter()
                .map(|p| format!("{} ({})", p.name, p.id.short()))
                .collect();
            return Err(format!(
                "Several devices match. Pick one with --to: {}",
                names.join(", ")
            ));
        }
        tokio::time::sleep(Duration::from_millis(200)).await;
    }
}

async fn ask(prompt: &str, lines: &mut tokio::io::Lines<BufReader<tokio::io::Stdin>>) -> bool {
    eprint!("{prompt} [y/N] ");
    matches!(lines.next_line().await, Ok(Some(l)) if l.trim().eq_ignore_ascii_case("y") || l.trim().eq_ignore_ascii_case("yes"))
}

fn human(bytes: u64) -> String {
    #[allow(clippy::cast_precision_loss)]
    let b = bytes as f64;
    match bytes {
        0..1024 => format!("{bytes} B"),
        1024..1_048_576 => format!("{:.1} KB", b / 1024.0),
        1_048_576..1_073_741_824 => format!("{:.1} MB", b / 1_048_576.0),
        _ => format!("{:.2} GB", b / 1_073_741_824.0),
    }
}

async fn send(
    node: &Node,
    mut events: UnboundedReceiver<Event>,
    to: Option<&str>,
    items: Vec<SendItem>,
    yes: bool,
) -> Res {
    let total: u64 = items.iter().map(|i| i.size).sum();
    let target = resolve_target(node, to).await?;
    let started = Instant::now();
    node.send(target, items).map_err(|e| e.to_string())?;
    let mut stdin = BufReader::new(tokio::io::stdin()).lines();
    let mut last_print = Instant::now();
    let mut done_bytes: std::collections::HashMap<u32, u64> = std::collections::HashMap::new();
    while let Some(ev) = events.recv().await {
        match ev {
            Event::PairingCode {
                session,
                peer,
                code,
            } => {
                eprintln!(
                    "First time with {}. Check that both screens show the same code:",
                    peer.name
                );
                eprintln!("    {}    {}", code.digits, code.emoji.join(" "));
                let ok = yes || ask("Do the codes match?", &mut stdin).await;
                let _ = node.confirm_pairing(session, ok);
            }
            Event::FingerprintChanged { peer, .. } => {
                eprintln!(
                    "Warning: {}'s identity changed. Compare the codes before continuing.",
                    peer.name
                );
            }
            Event::Progress { item_id, done, .. } => {
                done_bytes.insert(item_id, done);
                if last_print.elapsed() > Duration::from_millis(500)
                    && std::io::stderr().is_terminal()
                {
                    let sum: u64 = done_bytes.values().sum();
                    eprint!("\r{} of {}   ", human(sum), human(total));
                    last_print = Instant::now();
                }
            }
            Event::SessionDone { outcome, .. } => {
                let secs = started.elapsed().as_secs_f64();
                #[allow(clippy::cast_precision_loss)]
                let rate = outcome.bytes as f64 / secs.max(0.001) / 1_048_576.0;
                eprintln!(
                    "\rSent to {}. {} in {secs:.1} s ({rate:.0} MB/s).",
                    outcome.peer.name,
                    human(outcome.bytes)
                );
                if !outcome.failed.is_empty() {
                    eprintln!("{} item(s) failed.", outcome.failed.len());
                }
                node.shutdown().await;
                return if outcome.failed.is_empty() {
                    Ok(())
                } else {
                    Err("Some items failed.".into())
                };
            }
            Event::SessionFailed { error, kind, .. } => {
                node.shutdown().await;
                return Err(match kind {
                    zenfy_core::FailureKind::Declined => "They declined.".into(),
                    zenfy_core::FailureKind::PairingFailed => {
                        "The codes didn't match, so nothing was sent.".into()
                    }
                    zenfy_core::FailureKind::Unreachable => format!(
                        "Can't reach that device ({error}). Both devices must be on the same Wi-Fi."
                    ),
                    _ => format!("Transfer failed: {error}"),
                });
            }
            _ => {}
        }
    }
    Err("Stopped.".into())
}

async fn receive(node: &Node, mut events: UnboundedReceiver<Event>, yes: bool, once: bool) -> Res {
    eprintln!("{} is ready to receive. Port {}.", node.name(), node.port());
    let mut stdin = BufReader::new(tokio::io::stdin()).lines();
    loop {
        let ev = tokio::select! {
            ev = events.recv() => ev,
            _ = tokio::signal::ctrl_c() => None,
        };
        let Some(ev) = ev else { break };
        match ev {
            Event::PairingCode {
                session,
                peer,
                code,
            } => {
                eprintln!(
                    "{} wants to connect. Check that both screens show the same code:",
                    peer.name
                );
                eprintln!("    {}    {}", code.digits, code.emoji.join(" "));
                let ok = yes || ask("Do the codes match?", &mut stdin).await;
                let _ = node.confirm_pairing(session, ok);
            }
            Event::FingerprintChanged { peer, .. } => {
                eprintln!(
                    "Warning: {}'s identity changed. Compare the codes before accepting.",
                    peer.name
                );
            }
            Event::IncomingOffer {
                session,
                peer,
                items,
                verified,
            } => {
                let total: u64 = items.iter().map(|i| i.size).sum();
                let who = if verified {
                    peer.name.clone()
                } else {
                    format!("{} (unverified device)", peer.name)
                };
                eprintln!(
                    "{who} wants to send you {} item(s), {}:",
                    items.len(),
                    human(total)
                );
                for i in items.iter().take(10) {
                    eprintln!(
                        "  {}{}",
                        i.rel_path,
                        if i.path_ok {
                            ""
                        } else {
                            "  (unsafe name, skipped)"
                        }
                    );
                }
                if items.len() > 10 {
                    eprintln!("  … and {} more", items.len() - 10);
                }
                if yes || ask("Accept?", &mut stdin).await {
                    let _ = node.accept(session, None);
                } else {
                    let _ = node.decline(session);
                }
            }
            Event::TextReceived { text, .. } => println!("{text}"),
            Event::ItemCompleted { path: Some(p), .. } => eprintln!("Saved {}", p.display()),
            Event::ItemFailed {
                item_id, reason, ..
            } => eprintln!("Item {item_id} failed (code {reason})."),
            Event::SessionDone { outcome, .. } => {
                eprintln!(
                    "Received from {}. {}.",
                    outcome.peer.name,
                    human(outcome.bytes)
                );
                if once {
                    break;
                }
            }
            Event::SessionFailed { error, kind, .. } => {
                if kind != zenfy_core::FailureKind::Declined {
                    eprintln!("Transfer stopped: {error}");
                }
                if once {
                    break;
                }
            }
            _ => {}
        }
    }
    node.shutdown().await;
    Ok(())
}

/// `peers --watch`: one line per device found or lost, with the time since
/// start, refreshing discovery every 10 s like the app.
async fn watch_peers(node: &Node, mut events: UnboundedReceiver<Event>, wait: Duration) {
    let start = tokio::time::Instant::now();
    let deadline = start + wait;
    let mut refresh = tokio::time::interval(Duration::from_secs(10));
    refresh.tick().await;
    loop {
        tokio::select! {
            () = tokio::time::sleep_until(deadline) => break,
            _ = refresh.tick() => node.refresh_discovery(),
            ev = events.recv() => {
                let t = start.elapsed().as_secs();
                match ev {
                    Some(Event::PeerFound(p)) => {
                        let addrs: Vec<String> = p.addrs.iter().map(ToString::to_string).collect();
                        println!("{t:>4}s found {} {} {:?} {}", p.name, p.id, p.source, addrs.join(", "));
                    }
                    Some(Event::PeerLost(id)) => println!("{t:>4}s lost  {id}"),
                    Some(_) => {}
                    None => break,
                }
            }
        }
    }
}
