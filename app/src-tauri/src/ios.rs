//! iOS bridge: announces this device through Bonjour (ADR 0018).
//!
//! The core's `mdns-sd` announcements can't leave an iPhone without Apple's
//! multicast entitlement, so other devices would never list it. The
//! `tauri-plugin-zenfy-ios` plugin publishes the same service through the
//! system mDNS responder instead.

use tauri::{AppHandle, Manager, Wry};
use tauri_plugin_zenfy_ios::{Advert, ZenfyIos};
use zenfy_core::Node;

/// Publishes, or publishes again after a rename, this device's service.
pub fn advertise(app: &AppHandle, node: &Node) {
    let advert = Advert {
        instance: node.device_id().to_string(),
        port: node.port(),
        txt: node.mdns_txt(),
    };
    if let Err(e) = app.state::<ZenfyIos<Wry>>().advertise(advert) {
        eprintln!("zenfy: Bonjour advertising failed: {e}");
    }
}

/// The phone's languages, most preferred first.
pub fn languages(app: &AppHandle) -> Vec<String> {
    app.state::<ZenfyIos<Wry>>().languages()
}

/// The Bonjour service's state, for Settings.
pub fn status(app: &AppHandle) -> Option<String> {
    app.state::<ZenfyIos<Wry>>().status()
}

/// Photo and video extensions the Photos library takes.
const PHOTO_EXT: &[&str] = &[
    "jpg", "jpeg", "png", "heic", "heif", "gif", "webp", "tif", "tiff", "dng",
];
const VIDEO_EXT: &[&str] = &["mov", "mp4", "m4v", "3gp"];

/// Copies a received photo or video into Photos; other files are left alone.
pub fn save_media(app: &AppHandle, path: &std::path::Path) {
    let Some(ext) = path
        .extension()
        .and_then(|e| e.to_str())
        .map(str::to_ascii_lowercase)
    else {
        return;
    };
    let video = VIDEO_EXT.contains(&ext.as_str());
    if !video && !PHOTO_EXT.contains(&ext.as_str()) {
        return;
    }
    let path = path.to_string_lossy().into_owned();
    if let Err(e) = app.state::<ZenfyIos<Wry>>().save_to_photos(path, video) {
        eprintln!("zenfy: save to Photos failed: {e}");
    }
}
