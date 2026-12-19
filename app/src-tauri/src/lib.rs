//! Zenfy desktop shell: a thin bridge between the Svelte UI and `zenfy-core`.
//!
//! Commands map one-to-one to `Node` calls. Every command that touches the
//! node is `async`, so it runs on the Tokio runtime the node spawns tasks on. Events are forwarded on the
//! `zenfy://event` channel (see [`events`]). No transfer logic lives here.

// Tauri commands receive `State` and arguments by value by design.
#![allow(clippy::needless_pass_by_value)]

#[cfg(target_os = "android")]
mod android;
mod events;
#[cfg(target_os = "ios")]
mod ios;
mod shared;
#[cfg(desktop)]
mod tray;

use std::path::PathBuf;
use std::time::Duration;

use serde::Serialize;
use tauri::{AppHandle, Emitter, Manager, State};
use zenfy_core::history::HistoryEntry;
use zenfy_core::{Config, DeviceId, Node, SessionId, Target, text_item};

use crate::events::{Coalescer, UiPeer};

/// How often held progress is sent to the UI while a transfer runs.
const PROGRESS_INTERVAL: Duration = Duration::from_millis(100);

/// Event channel name.
const EVENT: &str = "zenfy://event";

struct AppState {
    node: Node,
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
    version: String,
    /// Phone or tablet: no folder picker, drag and drop or tray.
    mobile: bool,
}

/// Errors are sent to the UI as plain strings; the UI shows its own wording.
type CmdResult<T> = Result<T, String>;

fn parse_id(id: &str) -> CmdResult<DeviceId> {
    id.parse().map_err(|_| "invalid device id".to_owned())
}

#[tauri::command]
fn self_info(app: AppHandle, state: State<'_, AppState>) -> SelfInfo {
    let node = &state.node;
    SelfInfo {
        id: node.device_id().to_string(),
        name: node.name(),
        port: node.port(),
        ips: zenfy_core::local_ips()
            .iter()
            .map(ToString::to_string)
            .collect(),
        download_dir: node.download_dir().to_string_lossy().into_owned(),
        version: app.package_info().version.to_string(),
        mobile: cfg!(mobile),
    }
}

#[tauri::command]
fn peers(state: State<'_, AppState>) -> Vec<UiPeer> {
    state.node.peers().iter().map(UiPeer::from).collect()
}

/// How this device announces itself, when the OS does it (iOS Bonjour);
/// `None` elsewhere. Shown in Settings for device tests.
#[tauri::command]
async fn announce_status(app: AppHandle) -> Option<String> {
    #[cfg(target_os = "ios")]
    return ios::status(&app);
    #[cfg(not(target_os = "ios"))]
    {
        let _ = app;
        None
    }
}

/// The OS languages, most preferred first, where the web view can't tell
/// (iOS reports only the bundle's languages). Empty elsewhere: the UI uses
/// `navigator.languages`.
#[tauri::command]
async fn system_languages(app: AppHandle) -> Vec<String> {
    #[cfg(target_os = "ios")]
    return ios::languages(&app);
    #[cfg(not(target_os = "ios"))]
    {
        let _ = app;
        Vec::new()
    }
}

/// Asks the network again who is there. The UI calls it while it is on
/// screen; new devices then arrive as `peerFound` events.
#[tauri::command]
async fn refresh_peers(state: State<'_, AppState>) -> CmdResult<()> {
    state.node.refresh_discovery();
    Ok(())
}

#[tauri::command]
async fn send_paths(
    app: AppHandle,
    state: State<'_, AppState>,
    peer: String,
    paths: Vec<String>,
) -> CmdResult<SessionId> {
    let id = parse_id(&peer)?;
    let node = state.node.clone();
    // Walking a large folder can take a while: keep it off the UI thread.
    tokio::task::spawn_blocking(move || {
        // The Android picker returns content:// URIs; copy them to files.
        #[cfg(target_os = "android")]
        let paths = android::import(&app, paths)?;
        #[cfg(not(target_os = "android"))]
        let _ = &app;
        node.send_paths(Target::Peer(id), paths.iter().map(|p| to_path(p)).collect())
            .map_err(|e| e.to_string())
    })
    .await
    .map_err(|e| e.to_string())?
}

/// A picked file as a path. The iOS document and photo pickers return
/// `file://` URLs (percent-encoded), which are not paths: sending them as
/// they were failed every file send from an iPhone.
fn to_path(picked: &str) -> PathBuf {
    if picked.starts_with("file:")
        && let Ok(url) = url::Url::parse(picked)
        && let Ok(path) = url.to_file_path()
    {
        return path;
    }
    PathBuf::from(picked)
}

/// Files or text shared to Zenfy from another app, once. Empty on desktop.
#[tauri::command]
async fn take_shared(app: AppHandle) -> CmdResult<shared::Shared> {
    #[cfg(target_os = "android")]
    return tokio::task::spawn_blocking(move || android::take_shared(&app))
        .await
        .map_err(|e| e.to_string())?;
    #[cfg(not(target_os = "android"))]
    {
        let _ = app;
        Ok(shared::Shared::default())
    }
}

#[tauri::command]
async fn history(state: State<'_, AppState>) -> CmdResult<Vec<HistoryEntry>> {
    Ok(state.node.history())
}

#[tauri::command]
async fn clear_history(state: State<'_, AppState>) -> CmdResult<()> {
    state.node.clear_history().map_err(|e| e.to_string())
}

/// Settings the UI can change.
#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct UiSettings {
    name: String,
    download_dir: String,
    auto_accept_trusted: bool,
    trusted: Vec<UiTrusted>,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct UiTrusted {
    id: String,
    name: String,
    trusted_at: u64,
    auto_accept: bool,
}

#[tauri::command]
async fn settings(state: State<'_, AppState>) -> CmdResult<UiSettings> {
    let node = &state.node;
    Ok(UiSettings {
        name: node.name(),
        download_dir: node.download_dir().to_string_lossy().into_owned(),
        auto_accept_trusted: node.auto_accept_trusted(),
        trusted: node
            .trusted()
            .into_iter()
            .map(|(id, t)| UiTrusted {
                id: id.to_string(),
                name: t.name,
                trusted_at: t.trusted_at,
                auto_accept: t.auto_accept,
            })
            .collect(),
    })
}

#[tauri::command]
async fn set_name(app: AppHandle, state: State<'_, AppState>, name: String) -> CmdResult<()> {
    state.node.set_name(&name).map_err(|e| e.to_string())?;
    // iOS announces through Bonjour, not the core: publish the new name.
    #[cfg(target_os = "ios")]
    ios::advertise(&app, &state.node);
    #[cfg(not(target_os = "ios"))]
    let _ = app;
    Ok(())
}

#[tauri::command]
async fn set_download_dir(state: State<'_, AppState>, dir: String) -> CmdResult<()> {
    state
        .node
        .set_download_dir(PathBuf::from(dir))
        .map_err(|e| e.to_string())
}

#[tauri::command]
async fn set_auto_accept_trusted(state: State<'_, AppState>, on: bool) -> CmdResult<()> {
    state
        .node
        .set_auto_accept_trusted(on)
        .map_err(|e| e.to_string())
}

#[tauri::command]
async fn set_peer_auto_accept(state: State<'_, AppState>, id: String, on: bool) -> CmdResult<()> {
    state
        .node
        .set_auto_accept(parse_id(&id)?, on)
        .map(|_| ())
        .map_err(|e| e.to_string())
}

#[tauri::command]
async fn untrust(state: State<'_, AppState>, id: String) -> CmdResult<()> {
    state
        .node
        .untrust(parse_id(&id)?)
        .map(|_| ())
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
        #[cfg(target_os = "android")]
        if let zenfy_core::Event::ItemCompleted {
            path: Some(path), ..
        } = &event
        {
            let root = app.state::<AppState>().node.download_dir();
            android::publish(&app, root, path.clone());
        }
        #[cfg(target_os = "ios")]
        if let zenfy_core::Event::ItemCompleted {
            path: Some(path), ..
        } = &event
        {
            ios::save_media(&app, path);
        }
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
    let download_dir = default_download_dir(app)?;
    std::fs::create_dir_all(&download_dir)?;
    let saved = zenfy_core::store::load_settings(&data_dir);
    let download_dir = saved.download_dir.unwrap_or(download_dir);
    let mut config = Config::new(data_dir, download_dir);
    config.lang = system_lang();
    config.auto_accept_trusted = saved.auto_accept_trusted.unwrap_or(false);
    // Peers show a phone icon for us. Tablets also report a phone for now.
    #[cfg(mobile)]
    {
        config.dtype = zenfy_core::DeviceType::Phone;
    }
    // iOS drops the core's multicast sends; the app announces through
    // Bonjour instead (ADR 0018). A second, unsendable mdns-sd record would
    // only clash with it on the simulator.
    #[cfg(target_os = "ios")]
    {
        config.mdns_announce = false;
    }
    // The node spawns its tasks on the current Tokio runtime.
    let (node, rx) = tauri::async_runtime::block_on(async { Node::start(config) })?;
    app.manage(AppState { node });
    tauri::async_runtime::spawn(pump(app.clone(), rx));
    Ok(())
}

/// Where received files go unless the user picked another folder.
#[cfg(desktop)]
fn default_download_dir(app: &AppHandle) -> tauri::Result<PathBuf> {
    // Some Linux setups have no XDG download folder; fall back to ~/Downloads.
    Ok(app
        .path()
        .download_dir()
        .or_else(|_| app.path().home_dir().map(|h| h.join("Downloads")))?
        .join("Zenfy"))
}

/// On Android, files land in the app's own storage first: shared storage
/// can't take plain file writes on every supported version (min SDK 26), and
/// resume needs a real file to append to. See ADR 0013.
#[cfg(target_os = "android")]
fn default_download_dir(app: &AppHandle) -> tauri::Result<PathBuf> {
    Ok(app.path().app_local_data_dir()?.join("received"))
}

/// On iOS, files go to the app's Documents folder, which the Files app shows
/// under "On My iPhone > Zenfy" (`UIFileSharingEnabled`). See ADR 0015.
#[cfg(target_os = "ios")]
fn default_download_dir(app: &AppHandle) -> tauri::Result<PathBuf> {
    app.path().document_dir()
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
#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    let builder = tauri::Builder::default()
        .plugin(tauri_plugin_dialog::init())
        .plugin(tauri_plugin_opener::init());
    #[cfg(target_os = "android")]
    let builder = builder.plugin(android::init());
    #[cfg(target_os = "ios")]
    let builder = builder.plugin(tauri_plugin_zenfy_ios::init());
    // In-app updates from GitHub Releases, then a restart (ADR 0017).
    #[cfg(desktop)]
    let builder = builder
        .plugin(tauri_plugin_updater::Builder::new().build())
        .plugin(tauri_plugin_process::init());
    builder
        .setup(|app| {
            start_node(app.handle())?;
            #[cfg(target_os = "ios")]
            ios::advertise(app.handle(), &app.state::<AppState>().node);
            #[cfg(desktop)]
            tray::install(app.handle())?;
            Ok(())
        })
        .on_window_event(|window, event| {
            // Closing the window keeps Zenfy in the tray, still receiving.
            // Mobile has no tray; the OS owns the window lifecycle there.
            #[cfg(desktop)]
            if let tauri::WindowEvent::CloseRequested { api, .. } = event {
                api.prevent_close();
                let _ = window.hide();
            }
            #[cfg(mobile)]
            let _ = (window, event);
        })
        .invoke_handler(tauri::generate_handler![
            self_info,
            peers,
            refresh_peers,
            announce_status,
            system_languages,
            send_paths,
            take_shared,
            send_text,
            accept,
            decline,
            confirm_pairing,
            cancel,
            history,
            clear_history,
            settings,
            set_name,
            set_download_dir,
            set_auto_accept_trusted,
            set_peer_auto_accept,
            untrust
        ])
        .run(tauri::generate_context!())
        .expect("error while running Zenfy");
}

#[cfg(test)]
mod tests {
    use super::to_path;
    use std::path::PathBuf;

    #[test]
    fn file_urls_become_paths() {
        #[cfg(unix)]
        assert_eq!(
            to_path("file:///private/var/mobile/tmp/My%20Photo%20%C3%B1.jpg"),
            PathBuf::from("/private/var/mobile/tmp/My Photo ñ.jpg")
        );
        assert_eq!(to_path("/home/a/b c.txt"), PathBuf::from("/home/a/b c.txt"));
        assert_eq!(
            to_path("C:\\Users\\a.txt"),
            PathBuf::from("C:\\Users\\a.txt")
        );
    }
}
