//! The text functions of Python that differ from those of Rust.

pub(super) use crate::gateway::python::{is_space, strip, words};

pub(super) fn lstrip(text: &str) -> &str {
    text.trim_start_matches(is_space)
}

pub(super) fn rstrip(text: &str) -> &str {
    text.trim_end_matches(is_space)
}

/// Whether there is nothing to see: `not text.strip()`.
pub(super) fn is_blank(text: &str) -> bool {
    text.chars().all(is_space)
}

/// `text.splitlines()`.
pub(in crate::gateway) fn lines(text: &str) -> Vec<&str> {
    let (mut lines, mut rest) = (Vec::new(), text);
    while let Some(end) = rest.find(is_line_end) {
        lines.push(&rest[..end]);
        let after = &rest[end..];
        let length = if after.starts_with("\r\n") {
            2
        } else {
            after.chars().next().map_or(1, char::len_utf8)
        };
        rest = &after[length..];
    }
    if !rest.is_empty() {
        lines.push(rest);
    }
    lines
}

fn is_line_end(letter: char) -> bool {
    matches!(
        letter,
        '\n' | '\r' | '\x0b' | '\x0c' | '\x1c'..='\x1e' | '\u{85}' | '\u{2028}' | '\u{2029}'
    )
}

/// `len(text)`: the number of code points.
pub(super) fn len(text: &str) -> usize {
    text.chars().count()
}

/// The text without `suffix`, if it has that suffix. An empty suffix changes nothing.
pub(super) fn without_end<'t>(text: &'t str, suffix: &str) -> &'t str {
    text.strip_suffix(suffix).unwrap_or(text)
}

/// The place in bytes after the first `count` code points, or the end of the text.
pub(super) fn after_letters(text: &str, count: usize) -> usize {
    text.char_indices()
        .nth(count)
        .map_or(text.len(), |(place, _)| place)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The results come from the functions of Python with the same texts.
    #[test]
    fn text_is_cut_as_in_python() {
        assert_eq!(strip("\u{1c} a\u{a0}b \x1f\n"), "a\u{a0}b");
        assert_eq!(strip("\u{200b}a"), "\u{200b}a");
        assert_eq!(
            words("a\x1cb  c\u{2003}d").collect::<Vec<_>>(),
            ["a", "b", "c", "d"]
        );
        assert_eq!(
            lines("a\r\nb\n\nc\u{2028}d\x0be\n"),
            ["a", "b", "", "c", "d", "e"]
        );
        assert_eq!(lines(""), [""; 0]);
        assert_eq!(after_letters("aäb", 2), 3);
    }
}
