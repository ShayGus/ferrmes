//! White space, as Python sees it.

use ferrmes_types::Wtf8;

/// `text.strip()`. Unlike Rust, Python counts the four separators of ASCII as white space.
pub(crate) fn strip(text: &Wtf8) -> &Wtf8 {
    text.trim_matches(|point| point.is_char_and(is_whitespace))
}

pub(crate) fn is_whitespace(ch: char) -> bool {
    ch.is_whitespace() || ('\u{1c}'..='\u{1f}').contains(&ch)
}

pub(crate) fn is_blank(text: &(impl AsRef<Wtf8> + ?Sized)) -> bool {
    strip(text.as_ref()).is_empty()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_separators_of_ascii_are_white_space() {
        for (text, stripped) in [
            ("\u{1c}\u{1f} \u{85}a b\u{3000}\n", "a b"),
            ("\u{200b}", "\u{200b}"),
        ] {
            assert_eq!(strip(Wtf8::new(text)), Wtf8::new(stripped));
        }
        assert!(is_blank(" \u{1c} "));
    }
}
