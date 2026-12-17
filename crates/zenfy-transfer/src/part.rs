//! Partial files and their resume sidecars (PROTOCOL.md §9, ADR 0005).

use std::io;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};
use zenfy_proto::DeviceId;

/// Suffix of partial files.
pub(crate) const PART_SUFFIX: &str = ".zenfy-part";
const META_SUFFIX: &str = ".meta";
/// Checkpoint interval: the sidecar offset is updated after this many bytes.
pub(crate) const CHECKPOINT_BYTES: u64 = 64 << 20;

/// Sidecar contents.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct PartMeta {
    pub version: u8,
    pub sender: DeviceId,
    pub rel_path: String,
    pub size: u64,
    pub mtime: Option<u64>,
    /// Bytes known to be written and synced.
    pub offset: u64,
}

/// Path of the partial file for a final path.
pub(crate) fn part_path(final_path: &Path) -> PathBuf {
    let mut name = final_path
        .file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_default();
    // Keep the whole name within 255 bytes.
    while name.len() + PART_SUFFIX.len() > zenfy_proto::MAX_COMPONENT_LEN {
        name.pop();
    }
    name.push_str(PART_SUFFIX);
    final_path.with_file_name(name)
}

pub(crate) fn meta_path(part: &Path) -> PathBuf {
    let mut s = part.as_os_str().to_owned();
    s.push(META_SUFFIX);
    PathBuf::from(s)
}

pub(crate) fn write_meta(part: &Path, meta: &PartMeta) -> io::Result<()> {
    let bytes = postcard::to_allocvec(meta).map_err(|e| io::Error::other(e.to_string()))?;
    let tmp = meta_path(part).with_extension("meta.tmp");
    std::fs::write(&tmp, bytes)?;
    std::fs::rename(tmp, meta_path(part))
}

pub(crate) fn read_meta(part: &Path) -> Option<PartMeta> {
    let bytes = std::fs::read(meta_path(part)).ok()?;
    postcard::from_bytes(&bytes).ok()
}

/// Removes a partial file and its sidecar, ignoring missing files.
pub(crate) fn remove(part: &Path) {
    let _ = std::fs::remove_file(part);
    let _ = std::fs::remove_file(meta_path(part));
}

/// Returns the offset to resume from, if a matching partial file exists.
pub(crate) fn resume_offset(
    part: &Path,
    sender: DeviceId,
    rel_path: &str,
    size: u64,
    mtime: Option<u64>,
) -> Option<u64> {
    let meta = read_meta(part)?;
    let on_disk = std::fs::metadata(part).ok()?.len();
    let matches = meta.version == 1
        && meta.sender == sender
        && meta.rel_path == rel_path
        && meta.size == size
        && meta.mtime == mtime;
    if !matches {
        remove(part);
        return None;
    }
    let offset = meta.offset.min(on_disk).min(size);
    (offset > 0).then_some(offset)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn resume_requires_matching_metadata() {
        let tmp = tempfile::tempdir().expect("tmp");
        let part = part_path(&tmp.path().join("f.bin"));
        std::fs::write(&part, vec![0u8; 100]).expect("write");
        let meta = PartMeta {
            version: 1,
            sender: DeviceId([1; 16]),
            rel_path: "f.bin".into(),
            size: 1000,
            mtime: Some(5),
            offset: 80,
        };
        write_meta(&part, &meta).expect("meta");
        assert_eq!(
            resume_offset(&part, DeviceId([1; 16]), "f.bin", 1000, Some(5)),
            Some(80)
        );
        // A different size means a different file: discard the partial.
        assert_eq!(
            resume_offset(&part, DeviceId([1; 16]), "f.bin", 999, Some(5)),
            None
        );
        assert!(!part.exists());
    }

    #[test]
    fn part_names_stay_within_limits() {
        let long = "a".repeat(255);
        let p = part_path(Path::new(&long));
        assert!(p.file_name().map_or(0, std::ffi::OsStr::len) <= 255);
        assert!(p.to_string_lossy().ends_with(PART_SUFFIX));
    }
}
