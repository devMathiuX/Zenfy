//! Zenfy's iOS bridge (ADR 0018).
//!
//! iOS lets an app send multicast from its own sockets only with the
//! `com.apple.developer.networking.multicast` entitlement, which sideloaded
//! builds don't have. Without it, `mdns-sd` on an iPhone can still see other
//! devices, but its own announcements never leave the phone, so nobody sees
//! the iPhone. This plugin publishes the same `_zenfy._udp` service through
//! Bonjour (`NetService`), which goes through the system mDNS responder and
//! needs only `NSBonjourServices` and the local network permission.
//!
//! On other platforms the plugin does nothing.

use serde::Serialize;
use tauri::plugin::{Builder, TauriPlugin};
use tauri::{Manager, Runtime};

#[cfg(target_os = "ios")]
tauri::ios_plugin_binding!(init_plugin_zenfy_ios);

/// What to publish. Same instance name and TXT keys as `mdns-sd` uses on
/// other platforms (PROTOCOL.md §3.1).
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Advert {
    /// Service instance name: the device ID.
    pub instance: String,
    /// QUIC port.
    pub port: u16,
    /// TXT properties.
    pub txt: Vec<(String, String)>,
}

#[derive(Serialize)]
struct Payload {
    instance: String,
    port: u16,
    txt: std::collections::HashMap<String, String>,
}

/// Handle used to (re)publish the service.
pub struct ZenfyIos<R: Runtime> {
    #[cfg(target_os = "ios")]
    handle: tauri::plugin::PluginHandle<R>,
    #[cfg(not(target_os = "ios"))]
    _r: std::marker::PhantomData<fn() -> R>,
}

impl<R: Runtime> ZenfyIos<R> {
    /// Publishes (or replaces) this device's Bonjour service. The plugin
    /// withdraws it while the app is in the background and publishes it
    /// again when the app comes back, so peers don't list a suspended phone.
    ///
    /// # Errors
    /// Fails if the Swift side rejects the call.
    pub fn advertise(&self, advert: Advert) -> Result<(), String> {
        let payload = Payload {
            instance: advert.instance,
            port: advert.port,
            txt: advert.txt.into_iter().collect(),
        };
        #[cfg(target_os = "ios")]
        return self
            .handle
            .run_mobile_plugin::<serde::de::IgnoredAny>("advertise", payload)
            .map(|_| ())
            .map_err(|e| e.to_string());
        #[cfg(not(target_os = "ios"))]
        {
            let _ = payload;
            Ok(())
        }
    }
}

#[derive(Serialize)]
struct SavePayload {
    path: String,
    video: bool,
}

impl<R: Runtime> ZenfyIos<R> {
    /// Adds a received photo (or video, if `video`) to the Photos library.
    /// iOS asks the user once; the file stays where it was received.
    ///
    /// # Errors
    /// Fails if the Swift side rejects the call.
    pub fn save_to_photos(&self, path: String, video: bool) -> Result<(), String> {
        let payload = SavePayload { path, video };
        #[cfg(target_os = "ios")]
        return self
            .handle
            .run_mobile_plugin::<serde::de::IgnoredAny>("saveToPhotos", payload)
            .map(|_| ())
            .map_err(|e| e.to_string());
        #[cfg(not(target_os = "ios"))]
        {
            let _ = payload;
            Ok(())
        }
    }
}

#[cfg(target_os = "ios")]
#[derive(serde::Deserialize)]
struct LanguagesResponse {
    languages: Vec<String>,
}

impl<R: Runtime> ZenfyIos<R> {
    /// The phone's languages (BCP 47), most preferred first. Empty off iOS
    /// or if the call fails.
    #[must_use]
    pub fn languages(&self) -> Vec<String> {
        #[cfg(target_os = "ios")]
        return self
            .handle
            .run_mobile_plugin::<LanguagesResponse>("languages", ())
            .map(|r| r.languages)
            .unwrap_or_default();
        #[cfg(not(target_os = "ios"))]
        Vec::new()
    }
}

#[cfg(target_os = "ios")]
#[derive(serde::Deserialize)]
struct StatusResponse {
    status: String,
}

impl<R: Runtime> ZenfyIos<R> {
    /// What last happened to the Bonjour service, such as "published as …"
    /// or "publish failed: error -72000". `None` off iOS.
    #[must_use]
    pub fn status(&self) -> Option<String> {
        #[cfg(target_os = "ios")]
        return Some(
            self.handle
                .run_mobile_plugin::<StatusResponse>("status", ())
                .map_or_else(|e| format!("unknown: {e}"), |r| r.status),
        );
        #[cfg(not(target_os = "ios"))]
        None
    }
}

/// Builds the plugin. Use [`Manager::state`] with [`ZenfyIos`] to call it.
#[must_use]
pub fn init<R: Runtime>() -> TauriPlugin<R> {
    Builder::new("zenfy-ios")
        .setup(|app, _api| {
            #[cfg(target_os = "ios")]
            let state = ZenfyIos {
                handle: _api.register_ios_plugin(init_plugin_zenfy_ios)?,
            };
            #[cfg(not(target_os = "ios"))]
            let state = ZenfyIos::<R> {
                _r: std::marker::PhantomData,
            };
            app.manage(state);
            Ok(())
        })
        .build()
}
