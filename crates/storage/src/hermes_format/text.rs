//! Text, as Python sees it.

use std::str::Utf8Error;

use ferrmes_types::Wtf8;
use unicode_general_category::{GeneralCategory, get_general_category};

/// `text.strip()`. Unlike Rust, Python counts the four separators of ASCII as white space.
pub(crate) fn strip(text: &Wtf8) -> &Wtf8 {
    text.trim_matches(|point| point.is_char_and(is_whitespace))
}

pub(crate) fn is_whitespace(ch: char) -> bool {
    ch.is_whitespace() || ('\u{1c}'..='\u{1f}').contains(&ch)
}

/// If `\w` of `re` takes the character. The one of Rust has more, for example accents that stand alone.
pub(crate) fn is_word(ch: char) -> bool {
    use GeneralCategory::{
        DecimalNumber, LetterNumber, LowercaseLetter, ModifierLetter, OtherLetter, OtherNumber,
        TitlecaseLetter, UppercaseLetter,
    };
    ch == '_'
        || matches!(
            get_general_category(ch),
            DecimalNumber
                | LetterNumber
                | LowercaseLetter
                | ModifierLetter
                | OtherLetter
                | OtherNumber
                | TitlecaseLetter
                | UppercaseLetter
        )
}

pub(crate) fn is_blank(text: &(impl AsRef<Wtf8> + ?Sized)) -> bool {
    strip(text.as_ref()).is_empty()
}

/// The error of Python for bytes that are no text.
pub(crate) fn utf8_error(bytes: &[u8], error: Utf8Error) -> String {
    let start = error.valid_up_to();
    let damage = &bytes[start..];
    let (length, reason) = match (error.error_len(), damage) {
        (None, _) => (damage.len(), "unexpected end of data"),
        (Some(_), [0x80..0xC2 | 0xF5.., ..]) => (1, "invalid start byte"),
        (Some(length), _) => (length, "invalid continuation byte"),
    };
    let what = match damage {
        [byte, ..] if length == 1 => format!("byte 0x{byte:02x} in position {start}"),
        _ => format!("bytes in position {start}-{}", start + length - 1),
    };
    format!("'utf-8' codec can't decode {what}: {reason}")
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

    #[test]
    fn bytes_that_are_no_text_have_the_error_of_python() {
        for (bytes, expected) in [
            (&b"a\x80"[..], "byte 0x80 in position 1: invalid start byte"),
            (b"\xf5", "byte 0xf5 in position 0: invalid start byte"),
            (
                b"ab\xc3(",
                "byte 0xc3 in position 2: invalid continuation byte",
            ),
            (
                b"\xed\xa0\x80",
                "byte 0xed in position 0: invalid continuation byte",
            ),
            (
                b"\xf0\x9f\x98(",
                "bytes in position 0-2: invalid continuation byte",
            ),
            (b"\xc3", "byte 0xc3 in position 0: unexpected end of data"),
            (
                b"x\xe2\x82",
                "bytes in position 1-2: unexpected end of data",
            ),
        ] {
            let error = str::from_utf8(bytes).unwrap_err();
            let expected = format!("'utf-8' codec can't decode {expected}");
            assert_eq!(utf8_error(bytes, error), expected);
        }
    }
}
