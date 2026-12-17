//! Receiver-side sanitization of untrusted relative paths (PROTOCOL.md §8).
//!
//! The rules are applied identically on every platform, so a folder received
//! on Linux can later be copied to Windows unchanged.

use crate::{MAX_COMPONENT_LEN, MAX_PATH_LEN};

/// Why a relative path was rejected.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum PathError {
    /// The path is empty.
    #[error("empty path")]
    Empty,
    /// The path is longer than [`MAX_PATH_LEN`].
    #[error("path too long")]
    TooLong,
    /// The path is absolute or has a drive or UNC prefix.
    #[error("absolute path")]
    Absolute,
    /// A component is empty, `.` or `..`.
    #[error("invalid component")]
    BadComponent,
    /// A component contains `\`, `:`, NUL or a control character.
    #[error("forbidden character")]
    ForbiddenChar,
}

const WINDOWS_RESERVED: &[&str] = &[
    "CON", "PRN", "AUX", "NUL", "COM1", "COM2", "COM3", "COM4", "COM5", "COM6", "COM7", "COM8",
    "COM9", "LPT1", "LPT2", "LPT3", "LPT4", "LPT5", "LPT6", "LPT7", "LPT8", "LPT9",
];

/// Sanitizes a `/`-separated relative path from the network.
///
/// Returns the safe components, to be joined onto the destination directory.
///
/// # Errors
/// Rejects empty, over-long and absolute paths, `.`/`..`/empty components, and
/// components containing `\`, `:`, NUL or control characters.
pub fn sanitize(rel_path: &str) -> Result<Vec<String>, PathError> {
    if rel_path.is_empty() {
        return Err(PathError::Empty);
    }
    if rel_path.len() > MAX_PATH_LEN {
        return Err(PathError::TooLong);
    }
    if rel_path.starts_with('/') || rel_path.starts_with("\\\\") {
        return Err(PathError::Absolute);
    }
    let bytes = rel_path.as_bytes();
    if bytes.len() >= 2 && bytes[0].is_ascii_alphabetic() && bytes[1] == b':' {
        return Err(PathError::Absolute);
    }
    rel_path.split('/').map(sanitize_component).collect()
}

fn sanitize_component(c: &str) -> Result<String, PathError> {
    if c.is_empty() || c == "." || c == ".." {
        return Err(PathError::BadComponent);
    }
    if c.chars()
        .any(|ch| ch == '\\' || ch == ':' || ch.is_control())
    {
        return Err(PathError::ForbiddenChar);
    }
    let replaced: String = c
        .chars()
        .map(|ch| {
            if matches!(ch, '<' | '>' | '"' | '|' | '?' | '*') {
                '_'
            } else {
                ch
            }
        })
        .collect();
    let mut name = replaced.trim_end_matches(['.', ' ']).to_owned();
    let stem_len = name.split('.').next().unwrap_or_default().trim_end().len();
    if WINDOWS_RESERVED
        .iter()
        .any(|r| r.eq_ignore_ascii_case(&name[..stem_len]))
    {
        name.insert(stem_len, '_');
    }
    // Truncation can expose a trailing dot or space; trim again.
    let truncated = truncate_component(&name);
    let out = truncated.trim_end_matches(['.', ' ']);
    if out.is_empty() || out == "." || out == ".." {
        return Err(PathError::BadComponent);
    }
    Ok(out.to_owned())
}

/// Truncates to [`MAX_COMPONENT_LEN`] bytes on a char boundary, keeping a short
/// extension when there is one.
fn truncate_component(name: &str) -> String {
    if name.len() <= MAX_COMPONENT_LEN {
        return name.to_owned();
    }
    let (stem, ext) = match split_ext(name) {
        (stem, ext) if ext.len() <= 16 => (stem, ext),
        _ => (name, ""),
    };
    let budget = MAX_COMPONENT_LEN - ext.len();
    let mut end = budget.min(stem.len());
    while !stem.is_char_boundary(end) {
        end -= 1;
    }
    format!("{}{}", &stem[..end], ext)
}

/// Splits `"photo.tar.gz"` into `("photo.tar", ".gz")`. Dotfiles have no extension.
fn split_ext(name: &str) -> (&str, &str) {
    match name.rfind('.') {
        Some(i) if i > 0 => (&name[..i], &name[i..]),
        _ => (name, ""),
    }
}

/// Returns `name` with a collision suffix: `"a.txt"`, n=2 gives `"a (2).txt"`.
#[must_use]
pub fn with_collision_suffix(name: &str, n: u32) -> String {
    let (stem, ext) = split_ext(name);
    let suffix = format!(" ({n})");
    let mut stem = stem.to_owned();
    while stem.len() + suffix.len() + ext.len() > MAX_COMPONENT_LEN && !stem.is_empty() {
        stem.pop();
    }
    format!("{stem}{suffix}{ext}")
}

#[cfg(test)]
mod tests {
    use super::*;
    use proptest::prelude::*;

    #[test]
    fn accepts_nested_paths() {
        assert_eq!(
            sanitize("photos/2026/a.jpg"),
            Ok(vec!["photos".into(), "2026".into(), "a.jpg".into()])
        );
    }

    #[test]
    fn rejects_traversal_and_absolute() {
        for bad in [
            "../etc/passwd",
            "a/../../b",
            "/etc/passwd",
            "C:/x",
            "c:x",
            "\\\\srv\\share",
            "a//b",
            "./a",
            "a/",
        ] {
            assert!(sanitize(bad).is_err(), "{bad} should be rejected");
        }
    }

    #[test]
    fn rejects_backslash_colon_and_controls() {
        for bad in ["a\\b", "ab:c", "a\u{0}b", "a\nb", "a\u{7f}"] {
            assert_eq!(sanitize(bad), Err(PathError::ForbiddenChar), "{bad:?}");
        }
    }

    #[test]
    fn renames_windows_reserved_names() {
        assert_eq!(sanitize("con"), Ok(vec!["con_".into()]));
        assert_eq!(
            sanitize("dir/LPT1.txt"),
            Ok(vec!["dir".into(), "LPT1_.txt".into()])
        );
        assert_eq!(sanitize("console.txt"), Ok(vec!["console.txt".into()]));
    }

    #[test]
    fn replaces_invalid_chars_and_trims() {
        assert_eq!(sanitize("what?.txt"), Ok(vec!["what_.txt".into()]));
        assert_eq!(sanitize("name. . "), Ok(vec!["name".into()]));
        assert_eq!(sanitize("..."), Err(PathError::BadComponent));
    }

    #[test]
    fn truncates_long_names_keeping_extension() {
        let long = format!("{}.jpg", "é".repeat(200));
        let out = sanitize(&long).expect("ok");
        assert!(out[0].len() <= MAX_COMPONENT_LEN);
        assert_eq!(out[0].rsplit_once('.').map(|(_, e)| e), Some("jpg"));
    }

    #[test]
    fn truncation_never_yields_dot_components() {
        // Found by the path_sanitize fuzz target.
        let long = format!("..>>{}", "p".repeat(300));
        let out = sanitize(&long).expect("ok");
        assert!(out[0].len() <= MAX_COMPONENT_LEN);
        assert!(out[0].starts_with("..__"));
        let reserved = format!("AUX.{}", "x".repeat(300));
        let out = sanitize(&reserved).expect("ok");
        assert!(out[0].len() <= MAX_COMPONENT_LEN && out[0].starts_with("AUX_."));
        let dots = format!(".{}", ".".repeat(300));
        assert_eq!(sanitize(&dots), Err(PathError::BadComponent));
    }

    #[test]
    fn collision_suffix_goes_before_extension() {
        assert_eq!(with_collision_suffix("a.txt", 1), "a (1).txt");
        assert_eq!(
            with_collision_suffix("archive.tar.gz", 2),
            "archive.tar (2).gz"
        );
        assert_eq!(with_collision_suffix(".bashrc", 1), ".bashrc (1)");
    }

    proptest! {
        #[test]
        fn output_components_are_always_safe(s in "\\PC{0,300}") {
            if let Ok(parts) = sanitize(&s) {
                prop_assert!(!parts.is_empty());
                for p in parts {
                    prop_assert!(!p.is_empty());
                    prop_assert!(p != "." && p != "..");
                    prop_assert!(p.len() <= MAX_COMPONENT_LEN);
                    prop_assert!(!p.contains(['/', '\\', ':', '\0']));
                    prop_assert!(!p.chars().any(char::is_control));
                    prop_assert!(!p.ends_with(['.', ' ']));
                }
            }
        }

        #[test]
        fn suffix_stays_within_limit(s in "[a-z.]{1,300}", n in 1u32..10_000) {
            prop_assert!(with_collision_suffix(&s, n).len() <= MAX_COMPONENT_LEN);
        }
    }
}
