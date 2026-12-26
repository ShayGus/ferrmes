//! `repr()` of Python. Hermes makes the display identity of a message from it.

use std::fmt::Write as _;

use ferrmes_types::{Json, Wtf8};
use rusqlite::types::ValueRef;
use unicode_general_category::{GeneralCategory, get_general_category};

/// `repr(number)`. It differs from JSON only in the names of the numbers that are not finite.
pub(crate) fn float_repr(number: f64) -> String {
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

pub(crate) fn str_or_none_repr<T: AsRef<Wtf8> + ?Sized>(text: Option<&T>) -> String {
    text.map_or_else(|| "None".to_owned(), str_repr)
}

/// `repr(bytes)`.
pub(crate) fn bytes_repr(bytes: &[u8]) -> String {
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

/// `repr` of the value of a cell.
pub(crate) fn cell_repr(cell: ValueRef<'_>) -> String {
    match cell {
        ValueRef::Null => "None".to_owned(),
        ValueRef::Integer(number) => number.to_string(),
        ValueRef::Real(number) => float_repr(number),
        ValueRef::Text(text) => str_repr(&*String::from_utf8_lossy(text)),
        ValueRef::Blob(bytes) => bytes_repr(bytes),
    }
}

/// `repr(json.loads(json))`. The text of the JSON has the same commas and colons, so only words and strings change. It can
/// have thousands of levels, so this does not go into them.
pub(crate) fn json_repr(json: &Json) -> String {
    const WORDS: [(&str, &str); 6] = [
        ("null", "None"),
        ("true", "True"),
        ("false", "False"),
        ("NaN", "nan"),
        ("-Infinity", "-inf"),
        ("Infinity", "inf"),
    ];
    let mut rest = json.as_str();
    let mut repr = String::with_capacity(rest.len());
    while let Some(ch) = rest.chars().next() {
        let length = if ch == '"' {
            let length = string_length(rest);
            let text = Json::parse(&rest[..length])
                .ok()
                .and_then(|text| text.to_text());
            repr.push_str(&str_repr(&text.unwrap_or_default()));
            length
        } else if let Some((word, value)) = WORDS.iter().find(|(word, _)| rest.starts_with(word)) {
            repr.push_str(value);
            word.len()
        } else {
            repr.push(ch);
            ch.len_utf8()
        };
        rest = &rest[length..];
    }
    repr
}

/// The length of the string at the start, with its quotes.
fn string_length(json: &str) -> usize {
    let mut bytes = json.bytes().enumerate().skip(1);
    while let Some((place, byte)) = bytes.next() {
        match byte {
            b'\\' => {
                bytes.next();
            }
            b'"' => return place + 1,
            _ => {}
        }
    }
    json.len()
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
    use ferrmes_types::Wtf8Buf;
    use sha2::{Digest, Sha256};

    use super::*;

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

    #[test]
    fn json_has_the_repr_of_python() {
        for (json, repr) in [
            (
                "[null, true, false, NaN, -Infinity, Infinity, -1, 1.5e+300]",
                "[None, True, False, nan, -inf, inf, -1, 1.5e+300]",
            ),
            (
                r#"{"a": "it's \"x\"", "[": [], "": {}}"#,
                r#"{'a': 'it\'s "x"', '[': [], '': {}}"#,
            ),
            (
                r#"{"n\n\u00e9\ud83d": "null, true: \\"}"#,
                r"{'n\né\ud83d': 'null, true: \\'}",
            ),
        ] {
            let json = Json::parse(json).unwrap();
            assert_eq!(json_repr(&json), repr);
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
