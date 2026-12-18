//! On-disk state: identity key, settings and trust store.
//!
//! Phase 1 stores the identity in an app-private file (`0600` on Unix). OS
//! keystore integration (Keychain, Android Keystore, DPAPI, Secret Service)
//! arrives with the platform shells.

use std::collections::BTreeMap;
use std::io;
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

use serde::{Deserialize, Serialize};
use zenfy_crypto::Identity;
use zenfy_proto::{DeviceId, Fingerprint};

const IDENTITY_FILE: &str = "identity.key";
const TRUST_FILE: &str = "trusted.json";
const SETTINGS_FILE: &str = "settings.json";

fn write_private(path: &Path, bytes: &[u8]) -> io::Result<()> {
    let tmp = path.with_extension("tmp");
    {
        let mut opts = std::fs::OpenOptions::new();
        opts.create(true).truncate(true).write(true);
        #[cfg(unix)]
        std::os::unix::fs::OpenOptionsExt::mode(&mut opts, 0o600);
        let mut f = opts.open(&tmp)?;
        io::Write::write_all(&mut f, bytes)?;
        f.sync_all()?;
    }
    std::fs::rename(tmp, path)
}

/// Loads the identity from `dir`, creating one on first run.
///
/// # Errors
/// Fails if the file cannot be read or written, or holds an invalid key.
pub fn load_or_create_identity(dir: &Path) -> io::Result<Identity> {
    std::fs::create_dir_all(dir)?;
    let path = dir.join(IDENTITY_FILE);
    match std::fs::read(&path) {
        Ok(bytes) => Identity::from_pkcs8(&bytes)
            .map_err(|e| io::Error::new(io::ErrorKind::InvalidData, e.to_string())),
        Err(e) if e.kind() == io::ErrorKind::NotFound => {
            let id = Identity::generate().map_err(|e| io::Error::other(e.to_string()))?;
            write_private(&path, id.to_pkcs8())?;
            Ok(id)
        }
        Err(e) => Err(e),
    }
}

/// User settings persisted between runs.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Settings {
    /// Device name; `None` uses the generated default.
    pub device_name: Option<String>,
    /// Where received files go; `None` uses the platform default.
    pub download_dir: Option<PathBuf>,
    /// Auto-accept from trusted devices marked auto-accept.
    pub auto_accept_trusted: Option<bool>,
}

/// Loads settings, or defaults if missing or unreadable.
#[must_use]
pub fn load_settings(dir: &Path) -> Settings {
    std::fs::read(dir.join(SETTINGS_FILE))
        .ok()
        .and_then(|b| serde_json::from_slice(&b).ok())
        .unwrap_or_default()
}

/// Saves settings.
///
/// # Errors
/// Fails if the file cannot be written.
pub fn save_settings(dir: &Path, settings: &Settings) -> io::Result<()> {
    let bytes = serde_json::to_vec_pretty(settings).map_err(io::Error::other)?;
    write_private(&dir.join(SETTINGS_FILE), &bytes)
}

/// A trusted device.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct TrustedPeer {
    /// Pinned fingerprint (base32).
    pub fingerprint: String,
    /// Name at the time of pairing (display only).
    pub name: String,
    /// Unix seconds when paired.
    pub trusted_at: u64,
    /// Accept offers from this device without asking.
    #[serde(default)]
    pub auto_accept: bool,
}

/// How a device ID relates to the trust store.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TrustState {
    /// Known and the fingerprint matches.
    Trusted,
    /// Never paired.
    Unknown,
    /// Known, but presenting a different fingerprint: block and re-verify.
    Changed,
}

/// The set of trusted devices, persisted as JSON.
#[derive(Debug)]
pub struct TrustStore {
    path: PathBuf,
    peers: BTreeMap<String, TrustedPeer>,
}

impl TrustStore {
    /// Opens (or starts) the trust store in `dir`.
    #[must_use]
    pub fn open(dir: &Path) -> Self {
        let path = dir.join(TRUST_FILE);
        let peers = std::fs::read(&path)
            .ok()
            .and_then(|b| serde_json::from_slice(&b).ok())
            .unwrap_or_default();
        Self { path, peers }
    }

    /// Classifies a device.
    #[must_use]
    pub fn state(&self, id: DeviceId, fp: Fingerprint) -> TrustState {
        match self.peers.get(&id.to_string()) {
            None => TrustState::Unknown,
            Some(p) if p.fingerprint == fp.to_string() => TrustState::Trusted,
            Some(_) => TrustState::Changed,
        }
    }

    /// The pinned fingerprint for a device, if trusted.
    #[must_use]
    pub fn pinned(&self, id: DeviceId) -> Option<Fingerprint> {
        self.peers
            .get(&id.to_string())
            .and_then(|p| p.fingerprint.parse().ok())
    }

    /// Whether offers from `id` may be auto-accepted.
    #[must_use]
    pub fn auto_accept(&self, id: DeviceId) -> bool {
        self.peers
            .get(&id.to_string())
            .is_some_and(|p| p.auto_accept)
    }

    /// Trusts (or re-trusts) a device after pairing.
    ///
    /// # Errors
    /// Fails if the store cannot be saved.
    pub fn trust(&mut self, id: DeviceId, fp: Fingerprint, name: &str) -> io::Result<()> {
        let now = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map_or(0, |d| d.as_secs());
        let auto_accept = self.auto_accept(id);
        self.peers.insert(
            id.to_string(),
            TrustedPeer {
                fingerprint: fp.to_string(),
                name: name.to_owned(),
                trusted_at: now,
                auto_accept,
            },
        );
        self.save()
    }

    /// Updates the saved name of a trusted device after it was renamed.
    /// Does nothing (and writes nothing) for unknown devices or the same name.
    ///
    /// # Errors
    /// Fails if the store cannot be saved.
    pub fn rename(&mut self, id: DeviceId, name: &str) -> io::Result<()> {
        match self.peers.get_mut(&id.to_string()) {
            Some(p) if p.name != name && !name.is_empty() => {
                name.clone_into(&mut p.name);
                self.save()
            }
            _ => Ok(()),
        }
    }

    /// Sets auto-accept for a trusted device. Returns `false` if unknown.
    ///
    /// # Errors
    /// Fails if the store cannot be saved.
    pub fn set_auto_accept(&mut self, id: DeviceId, on: bool) -> io::Result<bool> {
        let Some(p) = self.peers.get_mut(&id.to_string()) else {
            return Ok(false);
        };
        p.auto_accept = on;
        self.save()?;
        Ok(true)
    }

    /// Removes a device. Returns `false` if it was not trusted.
    ///
    /// # Errors
    /// Fails if the store cannot be saved.
    pub fn remove(&mut self, id: DeviceId) -> io::Result<bool> {
        let removed = self.peers.remove(&id.to_string()).is_some();
        if removed {
            self.save()?;
        }
        Ok(removed)
    }

    /// All trusted devices, by device ID.
    #[must_use]
    pub fn list(&self) -> Vec<(DeviceId, TrustedPeer)> {
        self.peers
            .iter()
            .filter_map(|(k, v)| Some((k.parse().ok()?, v.clone())))
            .collect()
    }

    fn save(&self) -> io::Result<()> {
        let bytes = serde_json::to_vec_pretty(&self.peers).map_err(io::Error::other)?;
        write_private(&self.path, &bytes)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn identity_persists() {
        let dir = tempfile::tempdir().expect("tmp");
        let a = load_or_create_identity(dir.path()).expect("create");
        let b = load_or_create_identity(dir.path()).expect("load");
        assert_eq!(a.device_id(), b.device_id());
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let mode = std::fs::metadata(dir.path().join(IDENTITY_FILE))
                .expect("meta")
                .permissions()
                .mode();
            assert_eq!(mode & 0o777, 0o600);
        }
    }

    #[test]
    fn rename_keeps_trust() {
        let dir = tempfile::tempdir().expect("tmp");
        let mut store = TrustStore::open(dir.path());
        let fp = Fingerprint([3; 32]);
        let id = fp.device_id();
        store.trust(id, fp, "Old name").expect("trust");
        store.rename(id, "New name").expect("rename");
        let store = TrustStore::open(dir.path());
        assert_eq!(store.state(id, fp), TrustState::Trusted);
        assert_eq!(store.list()[0].1.name, "New name");
    }

    #[test]
    fn trust_states() {
        let dir = tempfile::tempdir().expect("tmp");
        let mut store = TrustStore::open(dir.path());
        let fp = Fingerprint([1; 32]);
        let id = fp.device_id();
        assert_eq!(store.state(id, fp), TrustState::Unknown);
        store.trust(id, fp, "Quiet Maple").expect("trust");
        let store = TrustStore::open(dir.path());
        assert_eq!(store.state(id, fp), TrustState::Trusted);
        assert_eq!(store.state(id, Fingerprint([2; 32])), TrustState::Changed);
        assert_eq!(store.pinned(id), Some(fp));
    }
}
