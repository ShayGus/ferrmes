//! Reads the JSON of Slack.

use std::borrow::Cow;

use regex::Regex;
use serde_json::Value;
use std::sync::LazyLock;

/// `json.loads(text)`. Slack cuts long texts, also in the middle of an emoji. Python can hold such a half and Rust
/// cannot, so it becomes U+FFFD, as in each text that Hermes gives to a chat or a client.
pub(crate) fn read(text: &str) -> serde_json::Result<Value> {
    serde_json::from_str(text).or_else(|error| match without_halves(text) {
        Cow::Owned(text) => serde_json::from_str(&text),
        Cow::Borrowed(_) => Err(error),
    })
}

/// `\\` is there so that the pattern does not take a backslash that belongs to the text. A whole pair stays as it is.
static ESCAPES: LazyLock<Option<Regex>> = LazyLock::new(|| {
    Regex::new(r"\\\\|\\u[dD][89abAB][0-9a-fA-F]{2}\\u[dD][c-fC-F][0-9a-fA-F]{2}|\\u[dD][89a-fA-F][0-9a-fA-F]{2}").ok()
});

fn without_halves(text: &str) -> Cow<'_, str> {
    const HALF: usize = r"\ud83d".len();
    let Some(escapes) = ESCAPES.as_ref() else {
        return text.into();
    };
    escapes.replace_all(text, |found: &regex::Captures<'_>| {
        let found = &found[0];
        if found.len() == HALF {
            r"\ufffd".to_owned()
        } else {
            found.to_owned()
        }
    })
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    #[test]
    fn half_of_an_emoji_does_not_stop_the_bot() {
        for (text, expected) in [
            (r#"{"text":"a\ud83d"}"#, json!({"text": "a\u{fffd}"})),
            (r#"["\ude00","\ud83d\ude00"]"#, json!(["\u{fffd}", "😀"])),
            (r#"["\\ud83d","\ud83d"]"#, json!([r"\ud83d", "\u{fffd}"])),
        ] {
            assert_eq!(read(text).unwrap(), expected, "{text}");
        }
        assert!(read("{").is_err());
    }
}
