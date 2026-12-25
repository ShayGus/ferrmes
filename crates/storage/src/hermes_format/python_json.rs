use std::io::{self, Write};

use serde::Serialize;
use serde_json::{Serializer, ser::Formatter};

/// The text that `json.dumps` of Python writes: with a space after each comma and each colon.
pub(crate) fn python_json(value: &impl Serialize) -> String {
    let mut text = Vec::new();
    let mut serializer = Serializer::with_formatter(&mut text, WithSpaces);
    // Only a map with a key that is no text can fail, and Hermes has none.
    value.serialize(&mut serializer).ok();
    String::from_utf8(text).unwrap_or_default()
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
}
