//! White space, as Python sees it.

/// `text.strip()`. Unlike Rust, Python counts the four separators of ASCII as white space.
pub(crate) fn strip(text: &str) -> &str {
    text.trim_matches(|ch: char| ch.is_whitespace() || ('\u{1c}'..='\u{1f}').contains(&ch))
}

pub(crate) fn is_blank(text: &str) -> bool {
    strip(text).is_empty()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_separators_of_ascii_are_white_space() {
        assert_eq!(strip("\u{1c}\u{1f} \u{85}a b\u{3000}\n"), "a b");
        assert_eq!(strip("\u{200b}"), "\u{200b}");
        assert!(is_blank(" \u{1c} "));
    }
}
