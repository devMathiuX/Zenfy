//! Platform-neutral pieces of the mobile bridge, kept here so desktop tests
//! cover them.

use std::path::Path;

use serde::{Deserialize, Serialize};

/// Files or text shared to Zenfy from another app (Android share sheet).
/// Always empty on desktop.
#[derive(Debug, Default, Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Shared {
    /// Files, already copied into the app's cache.
    pub paths: Vec<String>,
    /// Text, when no files were shared.
    pub text: Option<String>,
}

/// The folder of `file` under `root`, with `/` separators; `""` at the top
/// or when `file` is outside `root`.
#[cfg_attr(not(target_os = "android"), allow(dead_code))]
pub fn folder_under(root: &Path, file: &Path) -> String {
    file.parent()
        .and_then(|p| p.strip_prefix(root).ok())
        .map(|p| {
            p.components()
                .map(|c| c.as_os_str().to_string_lossy().into_owned())
                .collect::<Vec<_>>()
                .join("/")
        })
        .unwrap_or_default()
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::PathBuf;

    #[test]
    fn folder_under_root() {
        let root = PathBuf::from("/data/received");
        assert_eq!(folder_under(&root, &root.join("a.txt")), "");
        assert_eq!(
            folder_under(&root, &root.join("album").join("b.jpg")),
            "album"
        );
        assert_eq!(
            folder_under(&root, &root.join("album").join("2026").join("c.jpg")),
            "album/2026"
        );
        assert_eq!(folder_under(&root, Path::new("/elsewhere/d.txt")), "");
    }

    #[test]
    fn shared_serializes_camel_case() {
        let s = Shared {
            paths: vec!["/c/a".into()],
            text: None,
        };
        assert_eq!(
            serde_json::to_string(&s).unwrap_or_default(),
            r#"{"paths":["/c/a"],"text":null}"#
        );
    }
}
