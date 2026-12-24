//! `repr()` of Python. Hermes makes the display identity of a message from it.

use std::fmt::Write as _;

use unicode_general_category::{GeneralCategory, get_general_category};

/// `repr(number)`: Python writes `1e-05` and `1e+16`, where Rust writes `1e-5` and `1e16`.
pub(crate) fn float_repr(number: f64) -> String {
    let text = format!("{number:e}");
    match text
        .split_once('e')
        .map(|(digits, exponent)| (digits, exponent.parse::<i32>()))
    {
        Some((digits, Ok(exponent))) if !(-4..16).contains(&exponent) => {
            let sign = if exponent < 0 { '-' } else { '+' };
            format!("{digits}e{sign}{size:02}", size = exponent.abs())
        }
        _ => format!("{number:?}"),
    }
}

/// `repr(text)` of Python 3.14, which knows the characters of Unicode 16.
///
/// The crate `rustpython-literal` has this too, but with the characters of a newer Unicode. It gives another text for
/// 17,810 characters.
pub(crate) fn str_repr(text: &str) -> String {
    let quote = if text.contains('\'') && !text.contains('"') {
        '"'
    } else {
        '\''
    };
    let mut repr = String::with_capacity(text.len() + 2);
    repr.push(quote);
    for ch in text.chars() {
        let code = u32::from(ch);
        let written = match ch {
            '\n' => repr.write_str("\\n"),
            '\r' => repr.write_str("\\r"),
            '\t' => repr.write_str("\\t"),
            '\\' => repr.write_str("\\\\"),
            _ if ch == quote => write!(repr, "\\{ch}"),
            _ if is_printable(ch) => repr.write_char(ch),
            _ if code < 0x100 => write!(repr, "\\x{code:02x}"),
            _ if code < 0x1_0000 => write!(repr, "\\u{code:04x}"),
            _ => write!(repr, "\\U{code:08x}"),
        };
        debug_assert!(written.is_ok(), "a String takes each text");
    }
    repr.push(quote);
    repr
}

pub(crate) fn str_or_none_repr(text: Option<&str>) -> String {
    text.map_or_else(|| "None".to_owned(), str_repr)
}

/// `ch.isprintable()`.
fn is_printable(ch: char) -> bool {
    use GeneralCategory::{
        Control, Format, LineSeparator, ParagraphSeparator, PrivateUse, SpaceSeparator, Surrogate,
        Unassigned,
    };
    ch == ' '
        || !matches!(
            get_general_category(ch),
            Control
                | Format
                | LineSeparator
                | ParagraphSeparator
                | PrivateUse
                | SpaceSeparator
                | Surrogate
                | Unassigned
        )
}

/// `repr` of a tuple: `(1,)` and `(1, 2)`.
pub(crate) fn tuple_repr(items: &[String]) -> String {
    match items {
        [only] => format!("({only},)"),
        _ => format!("({})", items.join(", ")),
    }
}

#[cfg(test)]
mod tests {
    use sha2::{Digest, Sha256};

    use super::*;

    #[test]
    fn numbers_have_the_repr_of_python() {
        for (number, repr) in [
            (0.1, "0.1"),
            (1.0, "1.0"),
            (0.0001, "0.0001"),
            (1e-5, "1e-05"),
            (5e-324, "5e-324"),
            (9_999_999_999_999_998.0, "9999999999999998.0"),
            (1e16, "1e+16"),
            (123_456_789_012_345_680.0, "1.2345678901234568e+17"),
            (1.5e300, "1.5e+300"),
            (-1_798_040_474.654_014, "-1798040474.654014"),
        ] {
            assert_eq!(float_repr(number), repr);
        }
    }

    #[test]
    fn texts_have_the_repr_of_python() {
        for (text, repr) in [
            ("", "''"),
            ("it's", r#""it's""#),
            (r#"say "hi""#, r#"'say "hi"'"#),
            (r#"it's "x""#, r#"'it\'s "x"'"#),
            ("\\ \t\n\r\u{7}", r"'\\ \t\n\r\x07'"),
        ] {
            assert_eq!(str_repr(text), repr);
        }
    }

    /// The check sum of `"".join(repr(chr(code)) for code in range(0x110000) if not 0xD800 <= code < 0xE000)`.
    #[test]
    fn each_character_has_the_repr_of_python() {
        let reprs: String = ('\0'..=char::MAX)
            .map(|ch| str_repr(ch.encode_utf8(&mut [0; 4])))
            .collect();
        assert_eq!(
            base16ct::lower::encode_string(&Sha256::digest(reprs)),
            "ab2965c9f08f6cd6b1ee068dd448e44ccca27d6929011cc7b78aca63a7a0e7db"
        );
    }
}
