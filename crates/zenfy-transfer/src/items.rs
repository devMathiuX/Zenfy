//! Building the list of items to send from files, folders and text.

use std::io;
use std::path::{Path, PathBuf};
use std::time::UNIX_EPOCH;

use zenfy_proto::MAX_INLINE_TEXT_LEN;

/// Where an item's content comes from.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SendSource {
    /// A file on disk.
    File(PathBuf),
    /// An (empty) directory.
    Dir,
    /// Inline text (≤ 64 KiB).
    Text(String),
}

/// One item to offer.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SendItem {
    /// `/`-separated relative path shown to and used by the receiver.
    pub rel_path: String,
    /// Size in bytes.
    pub size: u64,
    /// Modification time (Unix seconds).
    pub mtime: Option<u64>,
    /// Content source.
    pub source: SendSource,
}

fn mtime(meta: &std::fs::Metadata) -> Option<u64> {
    meta.modified()
        .ok()?
        .duration_since(UNIX_EPOCH)
        .ok()
        .map(|d| d.as_secs())
}

fn name_of(path: &Path) -> io::Result<String> {
    path.file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .ok_or_else(|| io::Error::new(io::ErrorKind::InvalidInput, "path has no file name"))
}

/// Collects a file, or a folder recursively, into items.
///
/// Folder entries keep their structure under the folder's own name. Symbolic
/// links are skipped, so a transfer never escapes the chosen folder.
///
/// # Errors
/// Fails if `path` cannot be read.
pub fn collect_items(path: &Path) -> io::Result<Vec<SendItem>> {
    let meta = std::fs::symlink_metadata(path)?;
    let root = name_of(path)?;
    let mut out = Vec::new();
    if meta.is_dir() {
        walk(path, &root, &mut out)?;
    } else if meta.is_file() {
        out.push(SendItem {
            rel_path: root,
            size: meta.len(),
            mtime: mtime(&meta),
            source: SendSource::File(path.to_owned()),
        });
    }
    Ok(out)
}

fn walk(dir: &Path, rel: &str, out: &mut Vec<SendItem>) -> io::Result<()> {
    let mut entries: Vec<_> = std::fs::read_dir(dir)?.collect::<Result<_, _>>()?;
    entries.sort_by_key(std::fs::DirEntry::file_name);
    let before = out.len();
    for entry in entries {
        let meta = entry.metadata()?; // does not follow symlinks
        let child_rel = format!("{rel}/{}", entry.file_name().to_string_lossy());
        if meta.is_dir() {
            walk(&entry.path(), &child_rel, out)?;
        } else if meta.is_file() {
            out.push(SendItem {
                rel_path: child_rel,
                size: meta.len(),
                mtime: mtime(&meta),
                source: SendSource::File(entry.path()),
            });
        }
    }
    if out.len() == before {
        out.push(SendItem {
            rel_path: rel.to_owned(),
            size: 0,
            mtime: None,
            source: SendSource::Dir,
        });
    }
    Ok(())
}

/// Builds a text item. Text over 64 KiB is rejected; send it as a file instead.
///
/// # Errors
/// Fails if the text is longer than the inline limit.
pub fn text_item(text: String) -> io::Result<SendItem> {
    if text.len() > MAX_INLINE_TEXT_LEN {
        return Err(io::Error::new(
            io::ErrorKind::InvalidInput,
            "text over 64 KiB must be sent as a file",
        ));
    }
    Ok(SendItem {
        rel_path: "text.txt".into(),
        size: text.len() as u64,
        mtime: None,
        source: SendSource::Text(text),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn collects_nested_folders_and_empty_dirs() {
        let tmp = tempfile::tempdir().expect("tmp");
        let root = tmp.path().join("album");
        std::fs::create_dir_all(root.join("a/b")).expect("mkdir");
        std::fs::create_dir_all(root.join("empty")).expect("mkdir");
        std::fs::write(root.join("a/b/x.txt"), b"xx").expect("write");
        std::fs::write(root.join("top.txt"), b"t").expect("write");
        let items = collect_items(&root).expect("collect");
        let paths: Vec<_> = items.iter().map(|i| i.rel_path.as_str()).collect();
        assert_eq!(paths, ["album/a/b/x.txt", "album/empty", "album/top.txt"]);
        assert_eq!(items[0].size, 2);
        assert_eq!(items[1].source, SendSource::Dir);
    }

    #[test]
    fn rejects_large_text() {
        assert!(text_item("x".repeat(MAX_INLINE_TEXT_LEN + 1)).is_err());
        assert!(text_item("hi".into()).is_ok());
    }
}
