//! Transfer history, kept in `history.json` in the data directory.
//!
//! Entries are newest first and capped at [`MAX_ENTRIES`]. Each entry keeps
//! at most [`MAX_ITEMS`] item names so a 10,000-file transfer stays small on
//! disk; the counts stay exact.

use std::io;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

const HISTORY_FILE: &str = "history.json";

/// Most entries kept.
pub const MAX_ENTRIES: usize = 200;
/// Most item names kept per entry.
pub const MAX_ITEMS: usize = 50;

/// Which way a transfer went.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Direction {
    /// We sent.
    Sent,
    /// We received.
    Received,
}

/// One item of a transfer.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct HistoryItem {
    /// Relative path as offered.
    pub name: String,
    /// Size in bytes.
    pub size: u64,
    /// Where it was saved (received files only).
    pub path: Option<PathBuf>,
}

/// One finished transfer.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct HistoryEntry {
    /// Unix seconds when it finished.
    pub time: u64,
    /// Sent or received.
    pub direction: Direction,
    /// The other device (base32 ID), if known.
    pub peer_id: Option<String>,
    /// The other device's name at the time.
    pub peer_name: String,
    /// The first [`MAX_ITEMS`] items.
    pub items: Vec<HistoryItem>,
    /// Number of items offered.
    pub item_count: usize,
    /// Items that completed.
    pub completed: usize,
    /// Items that failed.
    pub failed: usize,
    /// Payload bytes moved.
    pub bytes: u64,
    /// `None` when the session finished; otherwise why it failed
    /// (`declined`, `cancelled`, …).
    pub failure: Option<String>,
    /// What the user picked to send (sent entries only), for "send again".
    #[serde(default)]
    pub roots: Vec<PathBuf>,
}

/// Loads the history, newest first. Missing or unreadable files give an
/// empty history.
#[must_use]
pub fn load(dir: &Path) -> Vec<HistoryEntry> {
    std::fs::read(dir.join(HISTORY_FILE))
        .ok()
        .and_then(|b| serde_json::from_slice(&b).ok())
        .unwrap_or_default()
}

/// Adds an entry at the front and saves, keeping [`MAX_ENTRIES`].
///
/// # Errors
/// Fails if the file cannot be written.
pub fn append(dir: &Path, mut entry: HistoryEntry) -> io::Result<()> {
    entry.items.truncate(MAX_ITEMS);
    let mut all = load(dir);
    all.insert(0, entry);
    all.truncate(MAX_ENTRIES);
    save(dir, &all)
}

/// Deletes all entries.
///
/// # Errors
/// Fails if the file cannot be written.
pub fn clear(dir: &Path) -> io::Result<()> {
    save(dir, &[])
}

fn save(dir: &Path, all: &[HistoryEntry]) -> io::Result<()> {
    let bytes = serde_json::to_vec(all).map_err(io::Error::other)?;
    let path = dir.join(HISTORY_FILE);
    let tmp = path.with_extension("tmp");
    std::fs::write(&tmp, bytes)?;
    std::fs::rename(tmp, path)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn entry(n: usize) -> HistoryEntry {
        HistoryEntry {
            time: n as u64,
            direction: Direction::Sent,
            peer_id: None,
            peer_name: format!("peer {n}"),
            items: (0..n)
                .map(|i| HistoryItem {
                    name: format!("f{i}"),
                    size: 1,
                    path: None,
                })
                .collect(),
            item_count: n,
            completed: n,
            failed: 0,
            bytes: n as u64,
            failure: None,
            roots: vec![],
        }
    }

    #[test]
    fn newest_first_and_capped() {
        let dir = tempfile::tempdir().expect("tempdir");
        assert_eq!(load(dir.path()), vec![]);
        for n in 0..MAX_ENTRIES + 5 {
            append(dir.path(), entry(n % 3)).expect("append");
        }
        let all = load(dir.path());
        assert_eq!(all.len(), MAX_ENTRIES);
        assert_eq!(all[0].time, ((MAX_ENTRIES + 4) % 3) as u64);
        clear(dir.path()).expect("clear");
        assert_eq!(load(dir.path()), vec![]);
    }

    #[test]
    fn item_names_are_capped_but_counts_kept() {
        let dir = tempfile::tempdir().expect("tempdir");
        append(dir.path(), entry(MAX_ITEMS + 10)).expect("append");
        let e = &load(dir.path())[0];
        assert_eq!(e.items.len(), MAX_ITEMS);
        assert_eq!(e.item_count, MAX_ITEMS + 10);
    }
}
