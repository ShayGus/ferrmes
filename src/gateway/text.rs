//! Text from JSON that can hold half of a surrogate pair. A Rust `String` cannot hold that.

use std::fmt;

use serde::{
    Deserialize, Deserializer, Serialize,
    de::{self, Visitor},
};
use serde_json::value::RawValue;

/// A JSON string that is sent back exactly as it came.
#[derive(Clone, Debug, Serialize)]
#[serde(transparent)]
pub(super) struct WireText {
    raw: Box<RawValue>,
    #[serde(skip)]
    readable: String,
}

impl WireText {
    /// The text for the model. Each half of a surrogate pair is replaced by U+FFFD, as Hermes does.
    pub(super) fn readable(&self) -> &str {
        &self.readable
    }
}

impl PartialEq for WireText {
    fn eq(&self, other: &Self) -> bool {
        self.raw.get() == other.raw.get()
    }
}

impl<'de> Deserialize<'de> for WireText {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        let raw = Box::<RawValue>::deserialize(deserializer)?;
        let readable = readable(&mut serde_json::Deserializer::from_str(raw.get()))
            .map_err(de::Error::custom)?;
        Ok(Self { raw, readable })
    }
}

/// Reads a JSON string and replaces each half of a surrogate pair by U+FFFD.
pub(super) fn readable<'de, D: Deserializer<'de>>(deserializer: D) -> Result<String, D::Error> {
    struct Bytes;

    impl Visitor<'_> for Bytes {
        type Value = String;

        fn expecting(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
            f.write_str("a string")
        }

        fn visit_bytes<E: de::Error>(self, bytes: &[u8]) -> Result<String, E> {
            Ok(replace_surrogates(bytes))
        }
    }

    // `serde_json` gives the bytes of a string with each half as three bytes that are not UTF-8.
    deserializer.deserialize_bytes(Bytes)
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
    fn half_a_surrogate_pair_is_replaced_for_the_model_but_kept_on_the_wire() {
        let sent = r#""a\ud83d b\ude00\ude00c""#;
        let text: WireText = serde_json::from_str(sent).unwrap();
        assert_eq!(text.readable(), "a\u{fffd} b\u{fffd}\u{fffd}c");
        assert_eq!(serde_json::to_string(&text).unwrap(), sent);
    }

    #[test]
    fn only_a_string_is_text() {
        for other in ["7", "null", "[97]", r#"{"a":"b"}"#] {
            assert!(serde_json::from_str::<WireText>(other).is_err(), "{other}");
        }
    }
}
