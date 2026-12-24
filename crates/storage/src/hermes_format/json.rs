//! JSON in the form of Python's `json` module.

use std::{io, str::from_utf8};

use serde::{Serialize, de::DeserializeOwned};
use serde_json::ser::{Formatter, Serializer};

use super::repr::float_repr;

/// The text of `json.dumps(value)`.
///
/// The crate `serde_json_pythonic` does this only for the spaces: it writes numbers such as `1e+16` as Rust does.
pub(crate) fn to_string(value: &(impl Serialize + ?Sized)) -> serde_json::Result<String> {
    let mut text = Vec::new();
    value.serialize(&mut Serializer::with_formatter(&mut text, PythonFormatter))?;
    String::from_utf8(text).map_err(serde::ser::Error::custom)
}

/// The text of a list or an object, or nothing for an empty one: Hermes leaves its cell empty.
pub(crate) fn to_string_if_any<'a, T>(items: &'a T) -> serde_json::Result<Option<String>>
where
    T: Serialize + ?Sized,
    &'a T: IntoIterator,
{
    if items.into_iter().next().is_none() {
        return Ok(None);
    }
    to_string(items).map(Some)
}

struct PythonFormatter;

impl Formatter for PythonFormatter {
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
        for ch in text.chars() {
            if matches!(ch, ' '..='~') {
                write!(to, "{ch}")?;
            } else {
                for unit in ch.encode_utf16(&mut [0; 2]) {
                    write!(to, "\\u{unit:04x}")?;
                }
            }
        }
        Ok(())
    }
}

/// `json.loads(text)`.
///
/// Python can hold three things that a [`serde_json::Value`] cannot. Half of a surrogate pair becomes U+FFFD, as in the
/// other texts of a chat. An integer above 64 bits becomes a floating point number. `NaN` and more than 127 levels are
/// errors.
pub(crate) fn from_str<T: DeserializeOwned>(text: &str) -> serde_json::Result<T> {
    serde_json::from_str(text).or_else(|_| serde_json::from_str(&replace_lone_surrogates(text)))
}

/// Puts `\ufffd` in place of each `\ud800` to `\udfff` that is not part of a pair.
fn replace_lone_surrogates(json: &str) -> String {
    let mut text = String::with_capacity(json.len());
    let mut rest = json;
    while let Some(start) = rest.find('\\') {
        let (before, escape) = rest.split_at(start);
        text.push_str(before);
        let unit_at = |start: usize| escape.get(start..).and_then(utf16_unit);
        let (kept, length) = match (unit_at(0), unit_at(6)) {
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
fn utf16_unit(text: &str) -> Option<u16> {
    let digits = text.strip_prefix("\\u")?.as_bytes().get(..4)?;
    u16::from_str_radix(from_utf8(digits).ok()?, 16).ok()
}

#[cfg(test)]
mod tests {
    use serde_json::{Value, json};

    use super::*;

    /// The texts in these tests come from Python 3.14.
    #[test]
    fn json_is_written_as_in_python() {
        let value = json!({
            "b": [1, true, null, "a\"\\/\n\u{1}\u{7f}é😀"], "a": {}, "c": [],
            "d": [0.5, 1.0, 1e16, 1.5e-5, 123_456.789, 0.0001, -0.0, 1_798_040_474.654_014],
        });
        assert_eq!(
            to_string(&value).unwrap(),
            r#"{"b": [1, true, null, "a\"\\/\n\u0001\u007f\u00e9\ud83d\ude00"], "a": {}, "c": [], "d": [0.5, 1.0, 1e+16, 1.5e-05, 123456.789, 0.0001, -0.0, 1798040474.654014]}"#
        );
    }

    #[test]
    fn a_lone_surrogate_is_replaced_and_a_pair_stays() {
        for (json, value) in [
            (
                r#"["a\ud800b", "\udc00", "\ud800\ud83d\ude00"]"#,
                json!(["a\u{fffd}b", "\u{fffd}", "\u{fffd}😀"]),
            ),
            (r#""\\ud800 \ud800""#, json!("\\ud800 \u{fffd}")),
            (r#""\u00e9 é""#, json!("é é")),
        ] {
            assert_eq!(from_str::<Value>(json).unwrap(), value, "{json}");
        }
        for damaged in ["", "{", r#""\ud800"#, r#""\ud8"#, "\\", r#""\é""#] {
            assert!(from_str::<Value>(damaged).is_err(), "{damaged}");
        }
    }
}
