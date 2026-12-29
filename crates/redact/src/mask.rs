//! What stands in the place of a key.

use std::sync::LazyLock;

use crate::pattern::{Flags, Pattern, Result, whole};

/// In place of a key where no part of it stays.
pub(crate) const HIDDEN: &str = "***";
pub(crate) const HIDDEN_PRIVATE_KEY: &str = "[REDACTED PRIVATE KEY]";

/// A shorter key is hidden as a whole.
const LEAST_LETTERS: usize = 18;
const LETTERS_AT_START: usize = 6;
const LETTERS_AT_END: usize = 4;

/// Hides a key. The person can still see which one of several long keys it is.
pub(crate) fn mask(key: &str) -> String {
    let letters: Vec<char> = key
        .chars()
        .filter(|letter| !is_invisible(*letter))
        .collect();
    if letters.is_empty() && !key.is_empty() {
        return String::new();
    }
    if letters.len() < LEAST_LETTERS {
        return HIDDEN.to_owned();
    }
    let start = letters[..LETTERS_AT_START].iter();
    let end = letters[letters.len() - LETTERS_AT_END..].iter();
    start.chain(&['.'; 3]).chain(end).collect()
}

/// How a rule hides a key.
#[derive(Clone, Copy, Debug)]
pub(crate) enum Hide<'p> {
    /// As [`mask`] does.
    KeepsEnds,
    /// For the content of a file: a program that copies the sign back into the file must not take it for a key. Only the
    /// known start of the key stays, which is one of these.
    OnlyKind(&'p [String]),
}

impl Hide<'_> {
    pub(crate) fn hide(self, key: &str) -> String {
        let Self::OnlyKind(starts) = self else {
            return mask(key);
        };
        starts
            .iter()
            .find(|start| !start.is_empty() && key.starts_with(*start))
            .map_or_else(
                || "«redacted-secret»".to_owned(),
                |start| format!("«redacted:{start}…»"),
            )
    }
}

fn is_invisible(letter: char) -> bool {
    letter.is_control()
        || matches!(letter, '\u{200b}'..='\u{200f}' | '\u{202a}'..='\u{202e}' | '\u{2060}'..='\u{2064}')
}

/// If an earlier rule put this in the place of a key. Hiding it again would remove the kind of the key.
pub(crate) fn is_masked(value: &str) -> bool {
    value == HIDDEN || value.starts_with("«redacted")
}

/// If `value` is only the sign of an earlier rule. `after` is the text that follows it.
pub(crate) fn is_marker(value: &str, after: &str) -> Result<bool> {
    static MARKER: LazyLock<Pattern> = LazyLock::new(|| {
        whole(
            r"\*{3}|«redacted(?::[^»\s]*|-secret)»|\[REDACTED(?: PRIVATE KEY\])?",
            Flags::NONE,
        )
    });
    if value == "[REDACTED" {
        return Ok(after.starts_with(" PRIVATE KEY]"));
    }
    MARKER.is_match(value)
}
