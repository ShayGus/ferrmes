use std::io::{self, Write};

use serde::Serialize;
use serde_json::{
    Serializer, Value,
    ser::{Formatter, PrettyFormatter},
};

/// The text that `json.dumps` of Python writes: with a space after each comma and each colon.
pub(crate) fn python_json(value: &impl Serialize) -> String {
    let mut text = Vec::new();
    let mut serializer = Serializer::with_formatter(&mut text, WithSpaces);
    // Only a map with a key that is no text can fail, and Hermes has none.
    value.serialize(&mut serializer).ok();
    String::from_utf8(text).unwrap_or_default()
}

/// The text of `json.dumps(value, indent=2, sort_keys=True)`: only ASCII.
pub(crate) fn python_json_in_lines(mut value: Value) -> String {
    value.sort_all_objects();
    let mut text = Vec::new();
    let mut serializer = Serializer::with_formatter(&mut text, InLines(PrettyFormatter::new()));
    let written = value.serialize(&mut serializer);
    debug_assert!(written.is_ok(), "each key is a text");
    String::from_utf8(text).unwrap_or_default()
}

struct InLines(PrettyFormatter<'static>);

impl Formatter for InLines {
    fn begin_array<W: Write + ?Sized>(&mut self, writer: &mut W) -> io::Result<()> {
        self.0.begin_array(writer)
    }

    fn end_array<W: Write + ?Sized>(&mut self, writer: &mut W) -> io::Result<()> {
        self.0.end_array(writer)
    }

    fn begin_array_value<W: Write + ?Sized>(
        &mut self,
        writer: &mut W,
        is_first: bool,
    ) -> io::Result<()> {
        self.0.begin_array_value(writer, is_first)
    }

    fn end_array_value<W: Write + ?Sized>(&mut self, writer: &mut W) -> io::Result<()> {
        self.0.end_array_value(writer)
    }

    fn begin_object<W: Write + ?Sized>(&mut self, writer: &mut W) -> io::Result<()> {
        self.0.begin_object(writer)
    }

    fn end_object<W: Write + ?Sized>(&mut self, writer: &mut W) -> io::Result<()> {
        self.0.end_object(writer)
    }

    fn begin_object_key<W: Write + ?Sized>(
        &mut self,
        writer: &mut W,
        is_first: bool,
    ) -> io::Result<()> {
        self.0.begin_object_key(writer, is_first)
    }

    fn begin_object_value<W: Write + ?Sized>(&mut self, writer: &mut W) -> io::Result<()> {
        self.0.begin_object_value(writer)
    }

    fn end_object_value<W: Write + ?Sized>(&mut self, writer: &mut W) -> io::Result<()> {
        self.0.end_object_value(writer)
    }

    fn write_string_fragment<W: Write + ?Sized>(
        &mut self,
        writer: &mut W,
        fragment: &str,
    ) -> io::Result<()> {
        for letter in fragment.chars() {
            if matches!(letter, ' '..='~') {
                writer.write_all(&[letter as u8])?;
                continue;
            }
            for unit in letter.encode_utf16(&mut [0; 2]) {
                write!(writer, "\\u{unit:04x}")?;
            }
        }
        Ok(())
    }
}

struct WithSpaces;

impl WithSpaces {
    fn separate<W: Write + ?Sized>(writer: &mut W, is_first: bool) -> io::Result<()> {
        if is_first {
            return Ok(());
        }
        writer.write_all(b", ")
    }
}

impl Formatter for WithSpaces {
    fn begin_array_value<W: Write + ?Sized>(
        &mut self,
        writer: &mut W,
        is_first: bool,
    ) -> io::Result<()> {
        Self::separate(writer, is_first)
    }

    fn begin_object_key<W: Write + ?Sized>(
        &mut self,
        writer: &mut W,
        is_first: bool,
    ) -> io::Result<()> {
        Self::separate(writer, is_first)
    }

    fn begin_object_value<W: Write + ?Sized>(&mut self, writer: &mut W) -> io::Result<()> {
        writer.write_all(b": ")
    }
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    /// The text is from `json.dumps` of Python 3.
    #[test]
    fn the_spaces_are_those_of_python() {
        let value = json!({"a": [1, 2], "b": {}, "c": [], "e": 1.0, "f": null, "g": {"h": true}});
        assert_eq!(
            python_json(&value),
            r#"{"a": [1, 2], "b": {}, "c": [], "e": 1.0, "f": null, "g": {"h": true}}"#
        );
    }

    /// The text is from `json.dumps(value, indent=2, sort_keys=True)` of Python 3.
    #[test]
    fn a_report_in_lines_is_that_of_python() {
        let value = json!({"b": [1, {"d": [], "c": {}}], "a": "é\u{7f}\n😀\"/"});
        assert_eq!(
            python_json_in_lines(value),
            r#"{
  "a": "\u00e9\u007f\n\ud83d\ude00\"/",
  "b": [
    1,
    {
      "c": {},
      "d": []
    }
  ]
}"#
        );
    }
}
