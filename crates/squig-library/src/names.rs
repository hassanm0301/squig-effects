// SPDX-License-Identifier: GPL-3.0-or-later
//! Turning names from the network into safe file and folder names.

/// Longest file or folder name the app creates, in bytes.
pub const MAX_NAME: usize = 120;

/// A name that is safe to use as one part of a path. Never empty, never longer than `max` bytes.
pub fn clean(name: &str, max: usize) -> String {
    let replaced: String = name
        .chars()
        .map(|c| match c {
            '/' | '\\' => '_',
            c if c.is_control() => '_',
            c => c,
        })
        .collect();
    let trimmed = trim(&replaced);
    let cut = trim(&trimmed[..trimmed.floor_char_boundary(max)]);
    if cut.is_empty() {
        "_".to_owned()
    } else {
        cut.to_owned()
    }
}

/// Without spaces around it and dots at the end. This also empties `.` and `..`.
fn trim(name: &str) -> &str {
    name.trim_start()
        .trim_end_matches(|c: char| c.is_whitespace() || c == '.')
}

#[cfg(test)]
mod tests {
    use super::*;
    use proptest::prelude::*;

    #[test]
    fn replaces_what_is_unsafe() {
        assert_eq!(clean("HD 490 / Pro\\X\n", 120), "HD 490 _ Pro_X_");
        assert_eq!(clean("  Name. . ", 120), "Name");
        assert_eq!(clean("../../etc/passwd", 120), ".._.._etc_passwd");
        for name in ["", ".", "..", "   ", "..."] {
            assert_eq!(clean(name, 120), "_");
        }
        assert_eq!(clean("水月雨 Ω", 120), "水月雨 Ω");
    }

    #[test]
    fn cuts_between_characters() {
        assert_eq!(clean("水月雨", 7), "水月");
        assert_eq!(clean("ab. cd", 4), "ab");
    }

    proptest! {
        #[test]
        fn is_always_one_path_part(name in "\\PC{0,80}|.{0,80}", max in 1usize..150) {
            let cleaned = clean(&name, max);
            prop_assert!(!cleaned.is_empty() && cleaned.len() <= max);
            prop_assert!(!cleaned.contains('/') && !cleaned.contains('\0'));
            prop_assert!(cleaned != "." && cleaned != "..");
            prop_assert_eq!(clean(&cleaned, max), cleaned);
        }
    }
}
