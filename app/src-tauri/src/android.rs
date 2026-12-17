//! Android bridge: calls into `ZenfyPlugin.kt` (ADR 0013).
//!
//! - Received files are moved to the shared `Downloads/Zenfy` folder.
//! - `content://` URIs from the picker and the share sheet are copied to
//!   files, because the core reads plain files.
//! - Loading the plugin starts the foreground service.

use std::path::PathBuf;

use serde::{Deserialize, Serialize};
use tauri::plugin::{Builder, PluginHandle, TauriPlugin};
use tauri::{AppHandle, Manager, Runtime, Wry};

use crate::shared::{Shared, folder_under};

/// Handle to the Kotlin plugin.
pub struct Android(PluginHandle<Wry>);

/// The Tauri plugin that registers `ZenfyPlugin.kt`.
pub fn init() -> TauriPlugin<Wry> {
    Builder::new("zenfy")
        .setup(|app, api| {
            let handle = api.register_android_plugin("app.zenfy", "ZenfyPlugin")?;
            app.manage(Android(handle));
            Ok(())
        })
        .build()
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct PublishArgs<'a> {
    path: &'a str,
    folder: String,
}

#[derive(Deserialize)]
struct PublishResult {
    #[allow(dead_code)] // Logged in debug builds only.
    uri: Option<String>,
}

#[derive(Serialize)]
struct ImportArgs<'a> {
    uris: &'a [String],
}

#[derive(Deserialize)]
struct Paths {
    paths: Vec<String>,
}

/// Moves a received file to `Downloads/Zenfy`, keeping its folder. Runs on a
/// blocking thread; failures leave the file in app storage.
pub fn publish<R: Runtime>(app: &AppHandle<R>, root: PathBuf, file: PathBuf) {
    let Some(android) = app.try_state::<Android>() else {
        return;
    };
    let handle = android.0.clone();
    tauri::async_runtime::spawn_blocking(move || {
        if !file.is_file() {
            return;
        }
        let Some(path) = file.to_str() else { return };
        let args = PublishArgs {
            path,
            folder: folder_under(&root, &file),
        };
        if let Err(e) = handle.run_mobile_plugin::<PublishResult>("publish", args) {
            eprintln!("zenfy: could not move {path} to Downloads: {e}");
        }
    });
}

/// Turns `content://` URIs into file paths; plain paths pass through.
pub fn import(app: &AppHandle, paths: Vec<String>) -> Result<Vec<String>, String> {
    let (uris, mut files): (Vec<String>, Vec<String>) =
        paths.into_iter().partition(|p| p.starts_with("content://"));
    if uris.is_empty() {
        return Ok(files);
    }
    let android = app.state::<Android>();
    let imported: Paths = android
        .0
        .run_mobile_plugin("importUris", ImportArgs { uris: &uris })
        .map_err(|e| e.to_string())?;
    files.extend(imported.paths);
    Ok(files)
}

/// Takes the pending share, if any.
pub fn take_shared(app: &AppHandle) -> Result<Shared, String> {
    let android = app.state::<Android>();
    android
        .0
        .run_mobile_plugin("takeShared", ())
        .map_err(|e| e.to_string())
}
