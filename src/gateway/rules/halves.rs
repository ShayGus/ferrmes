//! Texts with half of a surrogate pair, such as an emoji that a client cut in two.
//!
//! Python can hold such a text and Rust cannot. A function that gets one as a parameter stays in Python. In a value
//! that Python gives during the work of a function, the text becomes `{"$codes": [...]}`, which is a text again when it
//! goes back.

use std::borrow::Cow;

use serde::de::DeserializeOwned;
use serde_json::{json, value::RawValue};

use crate::gateway::text::WireText;

/// Whether a text of this JSON has a half. Python writes each letter that is not ASCII as an escape.
pub(super) fn has_one(json: &RawValue) -> bool {
    matches!(wrapped(json.get()), Cow::Owned(_))
}

pub(super) fn wrap(json: &mut Box<RawValue>) {
    if let Cow::Owned(text) = wrapped(json.get())
        && let Ok(value) = RawValue::from_string(text)
    {
        *json = value;
    }
}

/// Reads JSON. Only a type that takes each value of the wire, such as `Value`, can take a text with a half.
pub(super) fn read<T: DeserializeOwned>(json: &str) -> serde_json::Result<T> {
    serde_json::from_str(json).or_else(|error| match wrapped(json) {
        Cow::Owned(json) => serde_json::from_str(&json),
        Cow::Borrowed(_) => Err(error),
    })
}

/// The same JSON with `$codes` in place of each text with a half. The names in an object stay as they are.
fn wrapped(json: &str) -> Cow<'_, str> {
    if !json.contains("\\ud") {
        return json.into();
    }
    let mut result = String::new();
    let mut done = 0;
    let mut at = 0;
    while let Some(start) = json[at..].find('"').map(|start| at + start) {
        at = end_of_text(json, start);
        let text = &json[start..at];
        let is_name = json[at..].trim_start().starts_with(':');
        if !is_name && let Some(codes) = codes(text) {
            result += &json[done..start];
            result += &json!({"$codes": codes}).to_string();
            done = at;
        }
    }
    if done == 0 {
        return json.into();
    }
    result += &json[done..];
    result.into()
}

/// The place after the text that starts at `start`.
fn end_of_text(json: &str, start: usize) -> usize {
    let mut is_escaped = false;
    let end = json[start + 1..].find(|letter| {
        let is_end = letter == '"' && !is_escaped;
        is_escaped = letter == '\\' && !is_escaped;
        is_end
    });
    end.map_or(json.len(), |end| start + 1 + end + 1)
}

/// The letters of a text with a half. Other texts have none.
fn codes(text: &str) -> Option<Vec<u32>> {
    let text = text.contains("\\ud").then_some(text)?;
    serde_json::from_str::<WireText>(text).ok()?.codes()
}

#[cfg(test)]
mod tests {
    use serde_json::Value;

    use super::*;

    #[test]
    fn a_text_with_a_half_goes_through_rust() {
        let sent = r#"{"a":["é \"\ud83d\"",1],"b":"\ud83d\ude00","c":"\\ud83d"}"#;
        let read: Value = read(sent).unwrap();
        assert_eq!(
            read,
            json!({"a": [{"$codes": [233, 32, 34, 0xD83D, 34]}, 1], "b": "😀", "c": "\\ud83d"})
        );
    }

    #[test]
    fn a_type_with_a_real_text_does_not_take_a_half() {
        assert!(read::<String>(r#""a\ud83d""#).is_err());
        assert_eq!(read::<String>(r#""a\ud83d\ude00""#).unwrap(), "a😀");
    }

    #[test]
    fn only_a_half_counts() {
        for (json, expected) in [
            (r#""\ud83d""#, true),
            (r#"["\ud83d\ude00"]"#, false),
            (r#""\\ud83d""#, false),
        ] {
            let json = RawValue::from_string(json.to_owned()).unwrap();
            assert_eq!(has_one(&json), expected, "{json}");
        }
    }
}
