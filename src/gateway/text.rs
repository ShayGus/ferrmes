//! Text from JSON that can hold half of a surrogate pair. A Rust `String` cannot hold that.
//!
//! Hermes replaces each half in what it sends to a client or a model, and in the messages of a chat.

use std::fmt;

use serde::{
    Deserialize, Deserializer, Serialize,
    de::{self, Visitor},
};

/// A text from a client.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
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

/// Reads a JSON string and replaces each half of a surrogate pair by U+FFFD.
pub(super) fn readable<'de, D: Deserializer<'de>>(deserializer: D) -> Result<String, D::Error> {
    Ok(WireText::deserialize(deserializer)?.readable)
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
    fn two_texts_are_the_same_when_they_have_the_same_letters() {
        let text = |json: &str| serde_json::from_str::<WireText>(json).unwrap();
        assert_eq!(text(r#""\u00e9 \/""#), text(r#""é /""#));
        assert_eq!(text(r#""a\ud83d""#), text(r#""a\uD83D""#));
        assert_ne!(text(r#""a\ud83d""#), text(r#""a\ufffd""#));
        assert_ne!(text(r#""a\ud83d""#), text(r#""a\ud83e""#));
    }

    #[test]
    fn only_a_string_is_text() {
        for other in ["7", "null", "[97]", r#"{"a":"b"}"#] {
            assert!(serde_json::from_str::<WireText>(other).is_err(), "{other}");
        }
    }
}
