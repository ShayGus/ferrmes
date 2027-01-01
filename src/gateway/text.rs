//! Text from JSON that can hold half of a surrogate pair. A Rust `String` cannot hold that.
//!
//! Hermes replaces each half in what it sends to a client or a model, and in the messages of a chat.

use std::{collections::HashMap, fmt};

use ferrmes_types::{Json, Wtf8};
use indexmap::IndexMap;
use regex::{Regex, RegexBuilder};
use serde::{
    Deserialize, Deserializer, Serialize,
    de::{self, Visitor},
};
use serde_json::{Value, value::RawValue};

/// A pattern for small and capital letters.
#[expect(
    clippy::expect_used,
    reason = "the patterns never change, and the tests use each of them"
)]
pub(super) fn pattern(words: &str) -> Regex {
    let mut pattern = RegexBuilder::new(words);
    let pattern = pattern.case_insensitive(true);
    pattern.build().expect("the pattern is wrong")
}

/// `text.strip()`. Unlike Rust, Python counts the four separators of ASCII as white space.
pub(super) fn strip(text: &str) -> &str {
    text.trim_matches(|sign: char| sign.is_whitespace() || ('\u{1c}'..='\u{1f}').contains(&sign))
}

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

    pub(super) fn to_json(&self) -> Json {
        let as_sent = self.with_halves.as_deref().and_then(Wtf8::from_bytes);
        as_sent.map_or_else(|| Json::from(self.readable()), Json::from)
    }

    fn from_bytes(bytes: &[u8]) -> Self {
        let readable = replace_surrogates(bytes);
        let with_halves = (readable.as_bytes() != bytes).then(|| bytes.to_vec());
        Self {
            readable,
            with_halves,
        }
    }
}

impl From<&Wtf8> for WireText {
    fn from(text: &Wtf8) -> Self {
        Self::from_bytes(text.as_bytes())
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
                Ok(WireText::from_bytes(bytes))
            }
        }

        // `serde_json` gives the bytes of a string with each half as three bytes that are not UTF-8.
        deserializer.deserialize_bytes(Bytes)
    }
}

/// Reads JSON as Python does, which knows no largest number. `serde_json` takes no part of a text with a number that is
/// too large for it. Here only this number is null. A text that is not JSON is null too.
pub(super) fn read_json(text: &str) -> Value {
    /// `serde_json` takes no deeper values either.
    const DEEPEST: u32 = 128;
    read_value(text, DEEPEST)
}

fn read_value(text: &str, deepest: u32) -> Value {
    let value = serde_json::from_str(text);
    value
        .or_else(|_| read_parts(text, deepest))
        .unwrap_or_default()
}

/// Reads each part of a value alone.
fn read_parts(text: &str, deepest: u32) -> serde_json::Result<Value> {
    let Some(deepest) = deepest.checked_sub(1) else {
        return Ok(Value::Null);
    };
    let part = |part: &RawValue| read_value(part.get(), deepest);
    Ok(match text.trim_start().chars().next() {
        Some('{') => {
            let fields: IndexMap<String, &RawValue> = serde_json::from_str(text)?;
            let fields = fields.into_iter();
            fields.map(|(name, value)| (name, part(value))).collect()
        }
        Some('[') => {
            let parts: Vec<&RawValue> = serde_json::from_str(text)?;
            parts.into_iter().map(part).collect()
        }
        Some('"') => serde_json::from_str::<WireText>(text)?.readable.into(),
        _ => Value::Null,
    })
}

/// Reads a JSON string and replaces each half of a surrogate pair by U+FFFD.
pub(super) fn readable<'de, D: Deserializer<'de>>(deserializer: D) -> Result<String, D::Error> {
    Ok(WireText::deserialize(deserializer)?.readable)
}

/// The text of a message of a model. It is a text, or a list of texts and blocks with `between` between them, as
/// in `flatten_message_text` of Hermes.
pub(super) fn flatten(content: &RawValue, between: &str) -> String {
    let Ok(blocks) = serde_json::from_str::<Vec<&RawValue>>(content.get()) else {
        return text_of_block(content);
    };
    let texts = blocks.into_iter().map(text_of_block);
    let texts: Vec<_> = texts.filter(|text| !text.is_empty()).collect();
    texts.join(between)
}

fn text_of_block(block: &RawValue) -> String {
    const OTHER_KINDS: [&str; 5] = ["image", "image_url", "input_image", "audio", "input_audio"];
    const NAMES: [&str; 5] = [
        "text",
        "content",
        "input_text",
        "output_text",
        "summary_text",
    ];
    let read = |value: &RawValue| serde_json::from_str::<WireText>(value.get()).ok();
    if let Some(text) = read(block) {
        return text.readable;
    }
    let Ok(block) = serde_json::from_str::<HashMap<String, &RawValue>>(block.get()) else {
        return String::new();
    };
    let kind = block.get("type").and_then(|kind| read(kind));
    let is_text = kind.is_none_or(|kind| {
        let kind = kind.readable.trim().to_lowercase();
        !OTHER_KINDS.contains(&kind.as_str())
    });
    let mut texts = NAMES.iter().filter_map(|name| read(block.get(*name)?));
    texts
        .next()
        .filter(|_| is_text)
        .map_or_else(String::new, |text| text.readable)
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
    use serde_json::json;

    use super::*;

    #[test]
    fn plain_text_and_escapes_are_read() {
        let text: WireText = serde_json::from_str(r#""a\n\u00e9 \ud83d\ude00""#).unwrap();
        assert_eq!(text.readable(), "a\né 😀");
    }

    #[test]
    fn a_part_of_json_that_rust_cannot_hold_does_not_hide_the_others() {
        let large = format!("1{}", "0".repeat(400));
        let text =
            format!(r#" {{"a": [{large}, -1e999, 1.5], "b": "x\ud83d", "c": {{"d": {large}}}}}"#);
        let read = json!({"a": [null, null, 1.5], "b": "x\u{fffd}", "c": {"d": null}});
        assert_eq!(read_json(&text), read);
        assert_eq!(read_json(&large), Value::Null);
        for text in ["", "{", "[1,", r#"{"a": 1e999"#, "no"] {
            assert_eq!(read_json(text), Value::Null, "{text}");
        }
        // It ends, also for a text that is very deep.
        let deep = "[".repeat(60_000) + &"]".repeat(60_000);
        assert!(read_json(&deep).is_array());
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

    /// The cases of `test_flatten_message_text` in Hermes, and halves of a surrogate pair.
    #[test]
    fn a_text_can_come_in_blocks() {
        for (content, expected) in [
            (r#""a""#, "a"),
            ("null", ""),
            (r#"["a", null, "b"]"#, "a|b"),
            (
                r#"[{"type": "text", "text": "a\ud83d"}, {"text": "b"}]"#,
                "a\u{fffd}|b",
            ),
            (
                r#"[{"type": "output_text", "output_text": "a"}, {"content": "b"}]"#,
                "a|b",
            ),
            (
                r#"[{"type": " Image_URL ", "text": "a"}, {"type": "text"}, 5]"#,
                "",
            ),
            (r#"{"type": "text", "text": "a"}"#, "a"),
        ] {
            let content: &RawValue = serde_json::from_str(content).unwrap();
            assert_eq!(flatten(content, "|"), expected, "{content}");
        }
    }

    #[test]
    fn only_a_string_is_text() {
        for other in ["7", "null", "[97]", r#"{"a":"b"}"#] {
            assert!(serde_json::from_str::<WireText>(other).is_err(), "{other}");
        }
    }
}
