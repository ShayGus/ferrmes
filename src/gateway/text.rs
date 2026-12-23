//! Text from JSON that can hold half of a surrogate pair. A Rust `String` cannot hold that.
//!
//! Hermes replaces each half in what it sends to a client or a model, and in the messages of a chat.

use std::fmt::{self, Write};

use serde::{
    Deserialize, Deserializer, Serialize, Serializer,
    de::{self, Visitor},
    ser,
};
use serde_json::value::RawValue;

/// A text from a client.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize)]
#[serde(transparent)]
pub(super) struct WireText {
    /// The text with U+FFFD in place of each half of a surrogate pair.
    readable: String,
    /// The text as it came, if it has a half. Two texts with other halves are not the same message.
    #[serde(skip)]
    with_halves: Option<Vec<u8>>,
}

impl WireText {
    pub(super) fn readable(&self) -> &str {
        &self.readable
    }

    /// Adds a text at the end. Two halves that meet become one letter.
    pub(super) fn push(&mut self, next: &Self) -> serde_json::Result<()> {
        if self.with_halves.is_none() && next.with_halves.is_none() {
            self.readable += &next.readable;
            return Ok(());
        }
        let mut json = Vec::from(b"\"");
        for text in [&*self, next] {
            let mut part = Vec::new();
            text.serialize_exactly(&mut serde_json::Serializer::new(&mut part))?;
            json.extend_from_slice(part.get(1..part.len() - 1).unwrap_or_default());
        }
        json.push(b'"');
        *self = serde_json::from_slice(&json)?;
        Ok(())
    }

    /// The number of each letter and each half, or `None` for a text without a half.
    pub(super) fn codes(&self) -> Option<Vec<u32>> {
        let mut codes = Vec::new();
        let mut rest = &self.with_halves.as_ref()?[..];
        while let Some(chunk) = rest.utf8_chunks().next() {
            codes.extend(chunk.valid().chars().map(u32::from));
            rest = &rest[chunk.valid().len()..];
            if let Some((half, after)) = rest.split_first_chunk() {
                codes.push(code_of(*half).into());
                rest = after;
            }
        }
        Some(codes)
    }

    /// Writes the text as JSON that keeps each half, as an escape such as `\\ud83d`.
    pub(super) fn serialize_exactly<S: Serializer>(&self, to: S) -> Result<S::Ok, S::Error> {
        let Some(bytes) = &self.with_halves else {
            return self.readable.serialize(to);
        };
        let mut json = String::from("\"");
        let mut rest = &bytes[..];
        while let Some(chunk) = rest.utf8_chunks().next() {
            let valid = serde_json::to_string(chunk.valid()).map_err(ser::Error::custom)?;
            json += &valid[1..valid.len() - 1];
            rest = &rest[chunk.valid().len()..];
            if let Some((half, after)) = rest.split_first_chunk() {
                write!(json, "\\u{:04x}", code_of(*half)).map_err(ser::Error::custom)?;
                rest = after;
            }
        }
        json.push('"');
        RawValue::from_string(json)
            .map_err(ser::Error::custom)?
            .serialize(to)
    }
}

impl From<String> for WireText {
    fn from(readable: String) -> Self {
        Self {
            readable,
            with_halves: None,
        }
    }
}

impl<'de> Deserialize<'de> for WireText {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        struct Bytes;

        impl Visitor<'_> for Bytes {
            type Value = WireText;

            fn expecting(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
                f.write_str("a string")
            }

            fn visit_bytes<E: de::Error>(self, bytes: &[u8]) -> Result<WireText, E> {
                let readable = replace_surrogates(bytes);
                let with_halves = (readable.as_bytes() != bytes).then(|| bytes.to_vec());
                Ok(WireText {
                    readable,
                    with_halves,
                })
            }
        }

        // `serde_json` gives the bytes of a string with each half as three bytes that are not UTF-8.
        deserializer.deserialize_bytes(Bytes)
    }
}

/// The number of the half that these bytes stand for.
fn code_of([_, middle, last]: [u8; 3]) -> u16 {
    0xD000 | u16::from(middle & 0x3F) << 6 | u16::from(last & 0x3F)
}

fn replace_surrogates(mut bytes: &[u8]) -> String {
    const SURROGATE_BYTES: usize = 3;
    let mut text = String::with_capacity(bytes.len());
    while let Some(chunk) = bytes.utf8_chunks().next() {
        text.push_str(chunk.valid());
        bytes = &bytes[chunk.valid().len()..];
        if !chunk.invalid().is_empty() {
            text.push(char::REPLACEMENT_CHARACTER);
            bytes = bytes.get(SURROGATE_BYTES..).unwrap_or_default();
        }
    }
    text
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn plain_text_and_escapes_are_read() {
        let text: WireText = serde_json::from_str(r#""a\n\u00e9 \ud83d\ude00""#).unwrap();
        assert_eq!(text.readable(), "a\né 😀");
    }

    #[test]
    fn half_a_surrogate_pair_is_replaced() {
        let sent = r#""a\ud83d b\ude00\ude00c""#;
        let text: WireText = serde_json::from_str(sent).unwrap();
        assert_eq!(text.readable(), "a\u{fffd} b\u{fffd}\u{fffd}c");
        assert_eq!(
            serde_json::to_string(&text).unwrap(),
            "\"a\u{fffd} b\u{fffd}\u{fffd}c\""
        );
    }

    #[test]
    fn a_text_grows_and_two_halves_become_a_letter() {
        let mut whole = WireText::default();
        for part in [r#""a\"é""#, r#""\ud83d""#, r#""\ude00 b""#, r#""\ud83d""#] {
            whole.push(&serde_json::from_str(part).unwrap()).unwrap();
        }
        assert_eq!(whole.readable(), "a\"é😀 b\u{fffd}");
    }

    #[test]
    fn two_texts_are_the_same_when_they_have_the_same_letters() {
        let text = |json: &str| serde_json::from_str::<WireText>(json).unwrap();
        assert_eq!(text(r#""\u00e9 \/""#), text(r#""é /""#));
        assert_eq!(text(r#""a\ud83d""#), text(r#""a\uD83D""#));
        assert_ne!(text(r#""a\ud83d""#), text(r#""a\ufffd""#));
        assert_ne!(text(r#""a\ud83d""#), text(r#""a\ud83e""#));
    }

    #[test]
    fn a_half_stays_when_the_text_is_written() {
        let sent = r#""a\ud83d \\ud83d \u0001é\ude00😀""#;
        let text: WireText = serde_json::from_str(sent).unwrap();
        let mut json = Vec::new();
        text.serialize_exactly(&mut serde_json::Serializer::new(&mut json))
            .unwrap();
        let json = String::from_utf8(json).unwrap();
        assert_eq!(json, sent);
        assert_eq!(serde_json::from_str::<WireText>(&json).unwrap(), text);
    }

    #[test]
    fn only_a_string_is_text() {
        for other in ["7", "null", "[97]", r#"{"a":"b"}"#] {
            assert!(serde_json::from_str::<WireText>(other).is_err(), "{other}");
        }
    }
}
