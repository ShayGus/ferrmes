//! Text in the forms of Python.
//!
//! Hermes stores JSON from `json.dumps`, and it makes the identity of a message from the `repr` of its values. The
//! Python agent uses the same file, so each byte must be the same.

use std::{fmt::Write as _, io, str::from_utf8};

use serde::Serialize;
use serde_json::{
    Value,
    ser::{Formatter, Serializer},
};
use unicode_general_category::{GeneralCategory, get_general_category};

/// The text of `json.dumps(value)`.
///
/// The crate `serde_json_pythonic` does this only for the spaces: it writes numbers such as `1e+16` as Rust does.
pub(crate) fn dumps(value: &impl Serialize) -> serde_json::Result<String> {
    let mut text = Vec::new();
    value.serialize(&mut Serializer::with_formatter(&mut text, Dumps))?;
    String::from_utf8(text).map_err(serde::ser::Error::custom)
}

struct Dumps;

impl Formatter for Dumps {
    fn begin_array_value<W: ?Sized + io::Write>(
        &mut self,
        to: &mut W,
        is_first: bool,
    ) -> io::Result<()> {
        to.write_all(if is_first { b"" } else { b", " })
    }

    fn begin_object_key<W: ?Sized + io::Write>(
        &mut self,
        to: &mut W,
        is_first: bool,
    ) -> io::Result<()> {
        to.write_all(if is_first { b"" } else { b", " })
    }

    fn begin_object_value<W: ?Sized + io::Write>(&mut self, to: &mut W) -> io::Result<()> {
        to.write_all(b": ")
    }

    fn write_f64<W: ?Sized + io::Write>(&mut self, to: &mut W, number: f64) -> io::Result<()> {
        to.write_all(float_repr(number).as_bytes())
    }

    fn write_string_fragment<W: ?Sized + io::Write>(
        &mut self,
        to: &mut W,
        text: &str,
    ) -> io::Result<()> {
        for letter in text.chars() {
            if matches!(letter, ' '..='~') {
                write!(to, "{letter}")?;
            } else {
                for half in letter.encode_utf16(&mut [0; 2]) {
                    write!(to, "\\u{half:04x}")?;
                }
            }
        }
        Ok(())
    }
}

/// `json.loads(text)`, or nothing if the text is damaged.
///
/// Python can hold three things that a [`Value`] cannot. Half of a surrogate pair becomes U+FFFD, as in the other
/// texts of a chat. An integer above 64 bits becomes a floating point number. `NaN` and more than 127 levels count as
/// damage.
pub(crate) fn loads(text: &str) -> Option<Value> {
    serde_json::from_str(text)
        .or_else(|_| serde_json::from_str(&without_halves(text)))
        .ok()
}

/// Puts `\ufffd` in place of each `\ud800` to `\udfff` that is not part of a pair.
fn without_halves(json: &str) -> String {
    let mut text = String::with_capacity(json.len());
    let mut rest = json;
    while let Some(start) = rest.find('\\') {
        let (before, escape) = rest.split_at(start);
        text.push_str(before);
        let half_at = |place: usize| escape.get(place..).and_then(half);
        let (kept, length) = match (half_at(0), half_at(6)) {
            (Some(0xD800..0xDC00), Some(0xDC00..0xE000)) => (&escape[..12], 12),
            (Some(0xD800..0xE000), _) => ("\\ufffd", 6),
            _ => {
                let length = escape.chars().take(2).map(char::len_utf8).sum();
                (&escape[..length], length)
            }
        };
        text.push_str(kept);
        rest = &escape[length..];
    }
    text.push_str(rest);
    text
}

/// The number of a `\uXXXX` at the start of the text.
fn half(text: &str) -> Option<u16> {
    let digits = text.strip_prefix("\\u")?.as_bytes().get(..4)?;
    u16::from_str_radix(from_utf8(digits).ok()?, 16).ok()
}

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

/// `repr(text)` of Python 3.14, which knows the letters of Unicode 16.
///
/// The crate `rustpython-literal` has this too, but with the letters of a newer Unicode. It gives another text for
/// 17,810 letters.
pub(crate) fn str_repr(text: &str) -> String {
    let quote = if text.contains('\'') && !text.contains('"') {
        '"'
    } else {
        '\''
    };
    let mut repr = String::with_capacity(text.len() + 2);
    repr.push(quote);
    for letter in text.chars() {
        let code = u32::from(letter);
        let written = match letter {
            '\n' => repr.write_str("\\n"),
            '\r' => repr.write_str("\\r"),
            '\t' => repr.write_str("\\t"),
            '\\' => repr.write_str("\\\\"),
            _ if letter == quote => write!(repr, "\\{letter}"),
            _ if is_printable(letter) => repr.write_char(letter),
            _ if code < 0x100 => write!(repr, "\\x{code:02x}"),
            _ if code < 0x1_0000 => write!(repr, "\\u{code:04x}"),
            _ => write!(repr, "\\U{code:08x}"),
        };
        debug_assert!(written.is_ok(), "a String takes each text");
    }
    repr.push(quote);
    repr
}

/// `letter.isprintable()`.
fn is_printable(letter: char) -> bool {
    use GeneralCategory::{
        Control, Format, LineSeparator, ParagraphSeparator, PrivateUse, SpaceSeparator, Surrogate,
        Unassigned,
    };
    letter == ' '
        || !matches!(
            get_general_category(letter),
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

/// `text.strip()`. Unlike Rust, Python counts the four separators of ASCII as white space.
pub(crate) fn strip(text: &str) -> &str {
    text.trim_matches(is_space)
}

pub(crate) fn is_space(letter: char) -> bool {
    letter.is_whitespace() || ('\u{1c}'..='\u{1f}').contains(&letter)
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
    use serde_json::json;
    use sha2::{Digest, Sha256};

    use super::*;

    /// The texts in these tests come from Python 3.14.
    #[test]
    fn json_is_written_as_in_python() {
        let value = json!({
            "b": [1, true, null, "a\"\\/\n\u{1}\u{7f}é😀"], "a": {}, "c": [],
            "d": [0.5, 1.0, 1e16, 1.5e-5, 123_456.789, 0.0001, -0.0, 1_798_040_474.654_014],
        });
        assert_eq!(
            dumps(&value).unwrap(),
            r#"{"b": [1, true, null, "a\"\\/\n\u0001\u007f\u00e9\ud83d\ude00"], "a": {}, "c": [], "d": [0.5, 1.0, 1e+16, 1.5e-05, 123456.789, 0.0001, -0.0, 1798040474.654014]}"#
        );
    }

    #[test]
    fn half_of_a_letter_pair_is_replaced_and_a_pair_stays() {
        for (json, value) in [
            (
                r#"["a\ud800b", "\udc00", "\ud800\ud83d\ude00"]"#,
                json!(["a\u{fffd}b", "\u{fffd}", "\u{fffd}😀"]),
            ),
            (r#""\\ud800 \ud800""#, json!("\\ud800 \u{fffd}")),
            (r#""\u00e9 é""#, json!("é é")),
        ] {
            assert_eq!(loads(json), Some(value), "{json}");
        }
        for damaged in ["", "{", r#""\ud800"#, r#""\ud8"#, "\\", r#""\é""#] {
            assert_eq!(loads(damaged), None, "{damaged}");
        }
    }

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
    fn each_letter_has_the_repr_of_python() {
        let reprs: String = ('\0'..=char::MAX)
            .map(|letter| str_repr(letter.encode_utf8(&mut [0; 4])))
            .collect();
        assert_eq!(
            base16ct::lower::encode_string(&Sha256::digest(reprs)),
            "ab2965c9f08f6cd6b1ee068dd448e44ccca27d6929011cc7b78aca63a7a0e7db"
        );
    }

    #[test]
    fn the_separators_of_ascii_are_white_space() {
        assert_eq!(strip("\u{1c}\u{1f} \u{85}a b\u{3000}\n"), "a b");
        assert_eq!(strip("\u{200b}"), "\u{200b}");
    }
}
