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
            if let Some((&[_, middle, last], after)) = rest.split_first_chunk() {
                let half = 0xD000 | u16::from(middle & 0x3F) << 6 | u16::from(last & 0x3F);
                write!(json, "\\u{half:04x}").map_err(ser::Error::custom)?;
                rest = after;
            }
        }
        json.push('"');
        RawValue::from_string(json)
            .map_err(ser::Error::custom)?
            .serialize(to)
    }

    #[expect(
        clippy::ref_option,
        reason = "serde calls it with a reference to the field"
    )]
    pub(super) fn serialize_optional_exactly<S: Serializer>(
        text: &Option<Self>,
        to: S,
    ) -> Result<S::Ok, S::Error> {
        match text {
            Some(text) => text.serialize_exactly(to),
            None => to.serialize_none(),
        }
    }

    /// The bytes of a JSON text from [`Self::serialize_exactly`], with each half as three bytes and not as an
    /// escape. Hermes makes its check sums from these bytes.
    pub(super) fn bytes_of(json: &str) -> Vec<u8> {
        let mut bytes = Vec::with_capacity(json.len());
        let mut rest = json;
        while let Some((before, after)) = rest.split_once('\\') {
            bytes.extend(before.as_bytes());
            let half = after
                .strip_prefix("ud")
                .and_then(|after| u16::from_str_radix(after.get(..3)?, 16).ok())
                .filter(|half| *half >= 0x800);
            let length = if let Some(half) = half {
                let [high, low] = (0xD000 | half).to_be_bytes();
                bytes.extend([
                    0xED,
                    0x80 | (high & 0x0F) << 2 | low >> 6,
                    0x80 | low & 0x3F,
                ]);
                "ud83d".len()
            } else {
                // The letter after the sign belongs to it, also if it is the sign itself.
                bytes.push(b'\\');
                bytes.extend(after.bytes().take(1));
                1
            };
            rest = after.get(length..).unwrap_or_default();
        }
        bytes.extend(rest.as_bytes());
        bytes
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

    /// The check sum of a message keeps each half. The bytes come from `canonical_json(…).encode(errors="surrogatepass")`
    /// of Hermes.
    #[test]
    fn a_half_stays_in_the_file_and_in_the_check_sum() {
        let sent = r#""a\ud83d \\ud83d \u0001é\ude00😀""#;
        let text: WireText = serde_json::from_str(sent).unwrap();
        let mut json = Vec::new();
        text.serialize_exactly(&mut serde_json::Serializer::new(&mut json))
            .unwrap();
        let json = String::from_utf8(json).unwrap();
        assert_eq!(json, sent);
        assert_eq!(serde_json::from_str::<WireText>(&json).unwrap(), text);
        assert_eq!(
            WireText::bytes_of(&json),
            b"\"a\xed\xa0\xbd \\\\ud83d \\u0001\xc3\xa9\xed\xb8\x80\xf0\x9f\x98\x80\""
        );
    }

    #[test]
    fn only_a_string_is_text() {
        for other in ["7", "null", "[97]", r#"{"a":"b"}"#] {
            assert!(serde_json::from_str::<WireText>(other).is_err(), "{other}");
        }
    }
}
