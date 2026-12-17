//! Default locations and local addresses, without extra dependencies.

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
