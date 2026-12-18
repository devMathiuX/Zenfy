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

/// The Bonjour service's state, for Settings.
pub fn status(app: &AppHandle) -> Option<String> {
    app.state::<ZenfyIos<Wry>>().status()
}
