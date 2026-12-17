//! Default locations and local addresses, without extra dependencies.

use std::net::{IpAddr, UdpSocket};
use std::path::PathBuf;

fn home() -> PathBuf {
    std::env::var_os("HOME")
        .or_else(|| std::env::var_os("USERPROFILE"))
        .map_or_else(|| PathBuf::from("."), PathBuf::from)
}

/// Per-user data directory for Zenfy.
pub(crate) fn data_dir() -> PathBuf {
    if cfg!(windows) {
        if let Some(appdata) = std::env::var_os("APPDATA") {
            return PathBuf::from(appdata).join("Zenfy");
        }
    } else if cfg!(target_os = "macos") {
        return home().join("Library/Application Support/Zenfy");
    } else if let Some(xdg) = std::env::var_os("XDG_DATA_HOME") {
        return PathBuf::from(xdg).join("zenfy");
    }
    home().join(".local/share/zenfy")
}

/// Default folder for received files: `~/Downloads/Zenfy`.
pub(crate) fn download_dir() -> PathBuf {
    home().join("Downloads").join("Zenfy")
}

/// The address the OS would use to reach the LAN. No packet is sent:
/// connecting a UDP socket only selects a route.
pub(crate) fn local_ips() -> Vec<IpAddr> {
    let probe = |bind: &str, to: &str| -> Option<IpAddr> {
        let s = UdpSocket::bind(bind).ok()?;
        s.connect(to).ok()?;
        let ip = s.local_addr().ok()?.ip();
        (!ip.is_unspecified() && !ip.is_loopback()).then_some(ip)
    };
    // Documentation addresses (RFC 5737 / RFC 3849): routable lookups, never contacted.
    [
        probe("0.0.0.0:0", "192.0.2.1:9"),
        probe("[::]:0", "[2001:db8::1]:9"),
    ]
    .into_iter()
    .flatten()
    .collect()
}
