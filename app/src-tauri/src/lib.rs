//! Zenfy desktop shell: a thin bridge between the Svelte UI and `zenfy-core`.
//!
//! Commands map one-to-one to `Node` calls. Every command that touches the
//! node is `async`, so it runs on the Tokio runtime the node spawns tasks on. Events are forwarded on the
//! `zenfy://event` channel (see [`events`]). No transfer logic lives here.

// Tauri commands receive `State` and arguments by value by design.
#![allow(clippy::needless_pass_by_value)]

mod events;

use std::path::PathBuf;
use std::time::Duration;

use serde::Serialize;
use tauri::{AppHandle, Emitter, Manager, State};
use zenfy_core::{Config, DeviceId, Node, SessionId, Target, collect_items, text_item};

use crate::events::{Coalescer, UiPeer};

/// How often held progress is sent to the UI while a transfer runs.
const PROGRESS_INTERVAL: Duration = Duration::from_millis(100);

/// Event channel name.
const EVENT: &str = "zenfy://event";

struct AppState {
    node: Node,
    download_dir: PathBuf,
}

/// This device, for the home screen.
#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct SelfInfo {
    id: String,
    name: String,
    port: u16,
    ips: Vec<String>,
    download_dir: String,
    version: &'static str,
}

/// Errors are sent to the UI as plain strings; the UI shows its own wording.
type CmdResult<T> = Result<T, String>;

fn parse_id(id: &str) -> CmdResult<DeviceId> {
    id.parse().map_err(|_| "invalid device id".to_owned())
}

#[tauri::command]
fn self_info(state: State<'_, AppState>) -> SelfInfo {
    let node = &state.node;
    SelfInfo {
        id: node.device_id().to_string(),
        name: node.name().to_owned(),
        port: node.port(),
        ips: zenfy_core::local_ips()
            .iter()
            .map(ToString::to_string)
            .collect(),
        download_dir: state.download_dir.to_string_lossy().into_owned(),
        version: zenfy_core::VERSION,
    }
}

#[tauri::command]
fn peers(state: State<'_, AppState>) -> Vec<UiPeer> {
    state.node.peers().iter().map(UiPeer::from).collect()
}

#[tauri::command]
async fn send_paths(
    state: State<'_, AppState>,
    peer: String,
    paths: Vec<String>,
) -> CmdResult<SessionId> {
    let id = parse_id(&peer)?;
    // Walking a large folder can take a while: keep it off the UI thread.
    let items = tokio::task::spawn_blocking(move || {
        let mut items = Vec::new();
        for p in paths {
            let mut more = collect_items(std::path::Path::new(&p)).map_err(|e| e.to_string())?;
            items.append(&mut more);
        }
        Ok::<_, String>(items)
    })
    .await
    .map_err(|e| e.to_string())??;
    if items.is_empty() {
        return Err("nothing to send".into());
    }
    state
        .node
        .send(Target::Peer(id), items)
        .map_err(|e| e.to_string())
}

#[tauri::command]
async fn send_text(state: State<'_, AppState>, peer: String, text: String) -> CmdResult<SessionId> {
    let id = parse_id(&peer)?;
    let item = text_item(text).map_err(|e| e.to_string())?;
    state
        .node
        .send(Target::Peer(id), vec![item])
        .map_err(|e| e.to_string())
}

#[tauri::command]
async fn accept(state: State<'_, AppState>, session: SessionId) -> CmdResult<()> {
    state.node.accept(session, None).map_err(|e| e.to_string())
}

#[tauri::command]
async fn decline(state: State<'_, AppState>, session: SessionId) -> CmdResult<()> {
    state.node.decline(session).map_err(|e| e.to_string())
}

#[tauri::command]
async fn confirm_pairing(
    state: State<'_, AppState>,
    session: SessionId,
    matches: bool,
) -> CmdResult<()> {
    state
        .node
        .confirm_pairing(session, matches)
        .map_err(|e| e.to_string())
}

#[tauri::command]
async fn cancel(state: State<'_, AppState>, session: SessionId) -> CmdResult<()> {
    state.node.cancel(session);
    Ok(())
}

/// Forwards core events to the UI, holding progress for [`PROGRESS_INTERVAL`].
/// No timer runs while nothing is in flight.
async fn pump(app: AppHandle, mut rx: tokio::sync::mpsc::UnboundedReceiver<zenfy_core::Event>) {
    let mut c = Coalescer::default();
    // Deadline for the held progress; set when progress first arrives, so a
    // steady stream of events can't postpone the flush forever.
    let mut flush_at: Option<tokio::time::Instant> = None;
    loop {
        let event = if let Some(at) = flush_at {
            if let Ok(e) = tokio::time::timeout_at(at, rx.recv()).await {
                e
            } else {
                for e in c.flush() {
                    let _ = app.emit(EVENT, e);
                }
                flush_at = None;
                continue;
            }
        } else {
            rx.recv().await
        };
        let Some(event) = event else { break };
        for e in c.push(event) {
            let _ = app.emit(EVENT, e);
        }
        if !c.is_dirty() {
            flush_at = None;
        } else if flush_at.is_none() {
            flush_at = Some(tokio::time::Instant::now() + PROGRESS_INTERVAL);
        }
    }
}

fn start_node(app: &AppHandle) -> Result<(), Box<dyn std::error::Error>> {
    let data_dir = app.path().app_data_dir()?;
    // Some Linux setups have no XDG download folder; fall back to ~/Downloads.
    let download_dir = app
        .path()
        .download_dir()
        .or_else(|_| app.path().home_dir().map(|h| h.join("Downloads")))?
        .join("Zenfy");
    std::fs::create_dir_all(&download_dir)?;
    let mut config = Config::new(data_dir, download_dir.clone());
    config.lang = system_lang();
    // The node spawns its tasks on the current Tokio runtime.
    let (node, rx) = tauri::async_runtime::block_on(async { Node::start(config) })?;
    app.manage(AppState { node, download_dir });
    tauri::async_runtime::spawn(pump(app.clone(), rx));
    Ok(())
}

/// Spanish when the OS language is Spanish, English otherwise. Only used for
/// the generated device name; the UI picks its own language.
fn system_lang() -> zenfy_core::names::Lang {
    let lang = std::env::var("LANG")
        .or_else(|_| std::env::var("LC_ALL"))
        .unwrap_or_default();
    if lang.starts_with("es") {
        zenfy_core::names::Lang::Es
    } else {
        zenfy_core::names::Lang::En
    }
}

/// Builds and runs the app.
///
/// # Panics
/// If the webview cannot start; there is nothing useful to show then.
pub fn run() {
    tauri::Builder::default()
        .plugin(tauri_plugin_dialog::init())
        .plugin(tauri_plugin_opener::init())
        .setup(|app| {
            start_node(app.handle())?;
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            self_info,
            peers,
            send_paths,
            send_text,
            accept,
            decline,
            confirm_pairing,
            cancel
        ])
        .run(tauri::generate_context!())
        .expect("error while running Zenfy");
}
