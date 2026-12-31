//! Changes a text so that a chat app can take it.

mod markdown;
mod split;
mod table;

pub use markdown::without_markdown;
pub use split::{TextUnit, split};

/// The first characters of a text.
pub(crate) fn first_characters(text: &str, count: usize) -> &str {
    let end = text.char_indices().nth(count);
    end.map_or(text, |(end, _)| &text[..end])
}

/// The last characters of a text.
pub(crate) fn last_characters(text: &str, count: usize) -> &str {
    let start = text.char_indices().rev().take(count).last();
    start.map_or("", |(start, _)| &text[start..])
}

/// Only a command in a caption suppresses document inlining. The desktop can
/// prepend one or more full attachment lines, including paths with spaces.
pub(crate) fn caption_is_command(text: &str) -> bool {
    command_name(text).is_some()
}

pub(crate) fn command_name(text: &str) -> Option<&str> {
    use crate::python;
    let command = command_text(text).strip_prefix('/')?;
    let first = command
        .split(|ch| ch == '@' || python::is_whitespace(ch))
        .next()
        .unwrap_or_default();
    (!first.contains('/')).then_some(first)
}

/// `MessageEvent._command_text`: the text without space and attachment lines before it. A command starts here.
#[must_use]
pub fn command_text(text: &str) -> &str {
    use crate::python;
    let mut rest = python::strip_start(text);
    while let Some((line, suffix)) = rest.split_once('\n') {
        let Some((kind, path)) = line.split_once(':') else {
            break;
        };
        if path.is_empty()
            || !["@file", "@image", "@url"]
                .iter()
                .any(|name| kind.eq_ignore_ascii_case(name))
        {
            break;
        }
        rest = suffix;
    }
    python::strip_start(rest)
}

/// Prevent references in a channel-supplied name or preview from expanding.
/// Each match ends at the colon, so nested starts are visited in linear time.
pub(crate) fn inert_references(text: &str) -> String {
    use crate::python;
    let mut output = String::with_capacity(text.len());
    let mut start = 0;
    for (offset, _) in text.match_indices('@') {
        if text[..offset]
            .chars()
            .next_back()
            .is_some_and(|ch| ch == '/' || python::is_word(ch))
        {
            continue;
        }
        let rest = &text[offset + 1..];
        let simple = ["diff", "staged"].iter().any(|name| {
            rest.strip_prefix(name)
                .is_some_and(|suffix| !suffix.starts_with(python::is_word))
        });
        let named = rest.starts_with(|ch: char| ch.is_ascii_alphabetic())
            && rest
                .trim_start_matches(|ch| ch == '-' || python::is_word(ch))
                .strip_prefix(':')
                .is_some_and(|value| value == "\n" || !value.starts_with(python::is_whitespace));
        if simple || named {
            output.push_str(&text[start..offset]);
            output.push('＠');
            start = offset + 1;
        }
    }
    output.push_str(&text[start..]);
    output
}

#[cfg(test)]
mod reference_tests {
    use super::*;
    use crate::testing::read_json;
    use serde_json::{Value, json};

    #[test]
    fn command_captions_keep_the_file_out_of_the_arguments() {
        let cases = read_json::<Value>("support_cases.json");
        let expected = read_json::<Value>("support_answers.json");
        let actual = cases["captions"]
            .as_array()
            .unwrap()
            .iter()
            .map(|text| caption_is_command(text.as_str().unwrap()))
            .collect::<Vec<_>>();
        assert_eq!(json!(actual), expected["captions"]);
    }

    #[test]
    fn adapter_text_does_not_introduce_references() {
        let inputs = read_json::<Value>("support_cases.json");
        let expected = read_json::<Value>("support_answers.json");
        let actual = inputs["references"]
            .as_array()
            .unwrap()
            .iter()
            .map(|text| inert_references(text.as_str().unwrap()))
            .collect::<Vec<_>>();
        assert_eq!(json!(actual), expected["references"]);
        assert_eq!(
            inert_references(&"@a:".repeat(100_000)),
            "＠a:".repeat(100_000)
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// `MessageEvent._command_text` and `get_command` of Hermes: a file before a command is no text.
    #[test]
    fn a_command_can_stand_below_its_files() {
        for (text, name) in [
            ("/status", Some("status")),
            ("  \n /status", Some("status")),
            (
                "@image:/tmp/a.png\n@file:/tmp/b\n/status now",
                Some("status"),
            ),
            ("  @image:/tmp/a.png\n/status", Some("status")),
            ("@image:/tmp/a.png /status", None),
            ("Say /status", None),
        ] {
            assert_eq!(command_name(text), name, "{text}");
        }
    }
}
