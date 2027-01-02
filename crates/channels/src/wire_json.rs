//! The wire protocols use Python's JSON conventions for floats, spacing and Unicode.

use std::io::{self, Write};

use serde::Serialize;
use serde_json::{Serializer, Value, ser::Formatter};

/// `json.dumps(value)`
#[must_use]
pub fn ascii(value: &Value) -> String {
    render(value, true, false)
}

/// `json.dumps(value, ensure_ascii=False)`. `compact`: with the separators `,` and `:`.
#[must_use]
pub fn utf8(value: &Value, compact: bool) -> String {
    render(value, false, compact)
}

/// `json.dumps(value, sort_keys=True, separators=(',', ':'))`.
pub(crate) fn canonical(mut value: Value) -> String {
    value.sort_all_objects();
    render(&value, true, true)
}

#[expect(
    clippy::expect_used,
    reason = "a Value contains only JSON data and a Vec accepts every write"
)]
fn render(value: &Value, ascii: bool, compact: bool) -> String {
    let mut bytes = Vec::new();
    value
        .serialize(&mut Serializer::with_formatter(
            &mut bytes,
            Python { ascii, compact },
        ))
        .expect("an in-memory JSON value is serializable");
    String::from_utf8(bytes).expect("the formatter writes only UTF-8")
}

pub(super) fn write_spaced(
    writer: impl Write,
    value: &impl Serialize,
    ascii: bool,
) -> serde_json::Result<()> {
    value.serialize(&mut Serializer::with_formatter(
        writer,
        Python {
            ascii,
            compact: false,
        },
    ))
}

struct Python {
    ascii: bool,
    compact: bool,
}

impl Formatter for Python {
    fn begin_array_value<W: ?Sized + Write>(
        &mut self,
        writer: &mut W,
        first: bool,
    ) -> io::Result<()> {
        if first {
            Ok(())
        } else {
            writer.write_all(if self.compact { b"," } else { b", " })
        }
    }

    fn begin_object_key<W: ?Sized + Write>(
        &mut self,
        writer: &mut W,
        first: bool,
    ) -> io::Result<()> {
        self.begin_array_value(writer, first)
    }

    fn begin_object_value<W: ?Sized + Write>(&mut self, writer: &mut W) -> io::Result<()> {
        writer.write_all(if self.compact { b":" } else { b": " })
    }

    fn write_f64<W: ?Sized + Write>(&mut self, writer: &mut W, value: f64) -> io::Result<()> {
        writer.write_all(ferrmes_types::python_float(value).as_bytes())
    }

    fn write_raw_fragment<W: ?Sized + Write>(
        &mut self,
        writer: &mut W,
        text: &str,
    ) -> io::Result<()> {
        // Only strings can contain non-ASCII characters in valid raw JSON.
        self.write_string_fragment(writer, text)
    }

    fn write_string_fragment<W: ?Sized + Write>(
        &mut self,
        writer: &mut W,
        text: &str,
    ) -> io::Result<()> {
        if !self.ascii {
            return writer.write_all(text.as_bytes());
        }
        let mut start = 0;
        for (i, ch) in text.char_indices().filter(|(_, ch)| *ch >= '\x7f') {
            writer.write_all(&text.as_bytes()[start..i])?;
            for unit in ch.encode_utf16(&mut [0; 2]) {
                write!(writer, "\\u{unit:04x}")?;
            }
            start = i + ch.len_utf8();
        }
        writer.write_all(&text.as_bytes()[start..])
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn json_keeps_the_spaces_of_strings_and_the_digits_of_python() {
        let input = r#"{"א": ["a, b: c", "🌍", "\\u0020", 1e-5]}"#;
        let value = serde_json::from_str(input).unwrap();
        assert_eq!(utf8(&value, false), input.replace("1e-5", "1e-05"));
        assert_eq!(
            utf8(&value, true),
            r#"{"א":["a, b: c","🌍","\\u0020",1e-05]}"#
        );
        assert_eq!(
            ascii(&value),
            r#"{"\u05d0": ["a, b: c", "\ud83c\udf0d", "\\u0020", 1e-05]}"#
        );
        assert_eq!(ascii(&Value::from("\x7f\n\"")), r#""\u007f\n\"""#);
    }
}
