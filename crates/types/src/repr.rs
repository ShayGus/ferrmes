//! `repr()` of Python for the simple values.

use std::fmt::Write as _;

use unicode_general_category::{GeneralCategory, get_general_category};

use crate::{Json, Wtf8};

/// `repr(number)`. It differs from JSON only in the names of the numbers that are not finite.
#[must_use]
pub fn float_repr(number: f64) -> String {
    if number.is_finite() {
        Json::from(number).to_string()
    } else {
        number.to_string().to_lowercase()
    }
}

/// `repr(text)` of Python 3.14, which knows the characters of Unicode 16.
///
/// The crate `rustpython-literal` has this too, but with the characters of a newer Unicode. It gives another text for
/// 17,810 characters.
#[must_use]
pub fn str_repr(text: &(impl AsRef<Wtf8> + ?Sized)) -> String {
    let text = text.as_ref();
    let has = |ch: char| text.contains_code_point(ch.into());
    let quote = quote(has('\''), has('"'));
    let mut repr = String::with_capacity(text.len() + 2);
    repr.push(quote);
    for point in text.code_points() {
        match point.to_char() {
            Some(ch) if ch == quote || ch == '\\' => repr.extend(['\\', ch]),
            Some(ch) if is_printable(ch) => repr.push(ch),
            _ => push_escape(&mut repr, point.to_u32()),
        }
    }
    repr.push(quote);
    repr
}

/// `repr(bytes)`.
#[must_use]
pub fn bytes_repr(bytes: &[u8]) -> String {
    let quote = quote(bytes.contains(&b'\''), bytes.contains(&b'"'));
    let mut repr = format!("b{quote}");
    for byte in bytes {
        match char::from(*byte) {
            ch if ch == quote || ch == '\\' => repr.extend(['\\', ch]),
            ch @ ' '..='~' => repr.push(ch),
            _ => push_escape(&mut repr, (*byte).into()),
        }
    }
    repr.push(quote);
    repr
}

/// Python takes the quote that needs no escape, if there is one.
fn quote(has_single: bool, has_double: bool) -> char {
    if has_single && !has_double { '"' } else { '\'' }
}

fn push_escape(repr: &mut String, code: u32) {
    let written = match code {
        0x09 => repr.write_str("\\t"),
        0x0A => repr.write_str("\\n"),
        0x0D => repr.write_str("\\r"),
        _ if code < 0x100 => write!(repr, "\\x{code:02x}"),
        _ if code < 0x1_0000 => write!(repr, "\\u{code:04x}"),
        _ => write!(repr, "\\U{code:08x}"),
    };
    debug_assert!(written.is_ok(), "a String takes each text");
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

#[cfg(test)]
mod tests {
    use sha2::{Digest, Sha256};

    use super::*;
    use crate::Wtf8Buf;

    /// The texts in these tests come from Python 3.14.
    #[test]
    fn numbers_have_the_repr_of_python() {
        for (number, repr) in [
            (1.0, "1.0"),
            (1e-5, "1e-05"),
            (8.4e252, "8.4e+252"),
            (f64::NAN, "nan"),
            (f64::INFINITY, "inf"),
            (f64::NEG_INFINITY, "-inf"),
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
        let half = Wtf8Buf::from_wide(&[0x61, 0xD800, 0xDC00, 0xD800]);
        assert_eq!(str_repr(&half), "'a𐀀\\ud800'");
    }

    #[test]
    fn bytes_have_the_repr_of_python() {
        for (bytes, repr) in [
            (b"".as_slice(), "b''"),
            (b"it's", r#"b"it's""#),
            (b"it's \"x\"", r#"b'it\'s "x"'"#),
            (b"\\ \t\n\r\0\x7f\xff~", r"b'\\ \t\n\r\x00\x7f\xff~'"),
        ] {
            assert_eq!(bytes_repr(bytes), repr);
        }
    }

    /// The check sum of `"".join(repr(chr(code)) for code in range(0x110000) if not 0xD800 <= code < 0xE000)`.
    #[test]
    fn each_character_has_the_repr_of_python() {
        let reprs: String = ('\0'..=char::MAX)
            .map(|ch| str_repr(ch.encode_utf8(&mut [0; 4]) as &str))
            .collect();
        assert_eq!(
            base16ct::lower::encode_string(&Sha256::digest(reprs)),
            "ab2965c9f08f6cd6b1ee068dd448e44ccca27d6929011cc7b78aca63a7a0e7db"
        );
    }
}
