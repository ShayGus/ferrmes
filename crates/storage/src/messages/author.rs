//! Who wrote a message with the role of the user: a person, or Hermes itself.
//!
//! Hermes also gives a task to the model under this role, for example the summary of a chat that it made shorter. An
//! older Hermes stored no mark for that, so only the text shows it. The texts and the rules are those of
//! `session_rules/turns.py` of Hermes (MIT, see `test-kit/HERMES-LICENSE`).

use std::{borrow::Cow, sync::LazyLock};

use ferrmes_types::{Content, Json, Wtf8, Wtf8Buf};
use regex::Regex;
use serde::Deserialize;

use crate::{
    StoreError,
    hermes_format::{
        is_blank,
        repr::{bytes_repr, json_repr},
        strip,
    },
};

/// The kind of a message that a person sent into a running turn.
pub(super) const STEER: &str = "steer";
/// Stands before the summary, if Hermes put it at the end of an older message.
pub(super) const SUMMARY_DELIMITER: &str = "[END OF PRIOR CONTEXT — COMPACTION SUMMARY BELOW]";

/// The texts of Hermes v1.0.8 and of the older versions. `test-kit/store_oracle.py` wrote the file.
#[derive(Deserialize)]
struct InternalTexts {
    summary_starts: Vec<String>,
    requests: Vec<String>,
    request_starts: Vec<String>,
}

static INTERNAL: LazyLock<InternalTexts> = LazyLock::new(|| {
    #[expect(
        clippy::expect_used,
        reason = "the text is a part of the program, and a test reads it"
    )]
    serde_json::from_str(include_str!("internal_texts.json")).expect("the texts are JSON")
});

/// The text in which Hermes looks for its own words. In a list, a picture and the other parts have none. Each other value
/// is as Python prints it.
pub(super) fn text_of(content: &Content) -> Cow<'_, str> {
    match content {
        Content::Text(text) => Cow::Borrowed(text),
        Content::Json(json) => {
            let Some(parts) = json.to_items() else {
                return Cow::Owned(match json.to_text() {
                    Some(text) => text.into_string_lossy(),
                    None if json.is_null() => String::new(),
                    None => json_repr(json),
                });
            };
            let texts = parts
                .iter()
                .filter_map(text_of_part)
                .filter(|text| !text.is_empty())
                .map(Wtf8Buf::into_string_lossy);
            Cow::Owned(texts.collect::<Vec<_>>().join("\n"))
        }
        Content::Empty => Cow::Borrowed(""),
        Content::Bytes(bytes) => Cow::Owned(bytes_repr(bytes)),
    }
}

pub(super) fn text_of_part(part: &Json) -> Option<Wtf8Buf> {
    part.to_text().or_else(|| part.get("text")?.to_text())
}

/// Whether the message has the summary of a chat that Hermes made shorter.
#[must_use]
pub fn is_summary(content: &Content) -> bool {
    let text = text_of(content);
    let summary = match text.split_once(SUMMARY_DELIMITER) {
        Some((_, summary)) => summary,
        None => &text,
    };
    starts_summary(Wtf8::new(summary))
}

/// Whether the text is a summary that the model wrote again in its own words. Only the start and the heading of the task
/// are still those of Hermes.
#[must_use]
pub fn is_paraphrased_summary(content: &Content) -> bool {
    const START: &str = "[CONTEXT COMPACTION — REFERENCE ONLY]";
    static TASK: LazyLock<Option<Regex>> = LazyLock::new(|| {
        Regex::new(r"(?m)^(?:## Historical Task Snapshot|## Active Task)[\s\x1c-\x1f]*\n").ok()
    });
    let text = text_of(content);
    let summary = text
        .split_once(SUMMARY_DELIMITER)
        .map_or(&*text, |(_, summary)| summary);
    let summary = summary.trim_start_matches(crate::hermes_format::is_whitespace);
    let Some(rest) = summary.strip_prefix(START) else {
        return false;
    };
    let head: String = rest.chars().take(400).collect();
    let head = head.to_lowercase();
    (head.contains("compacted") || head.contains("handoff"))
        && TASK.as_ref().is_some_and(|task| task.is_match(summary))
}

pub(super) fn starts_summary(text: &Wtf8) -> bool {
    let text =
        text.trim_start_matches(|point| point.is_char_and(crate::hermes_format::is_whitespace));
    INTERNAL
        .summary_starts
        .iter()
        .any(|start| text.starts_with(start.as_str()))
}

/// Whether a person wrote the message. It is not a [summary](is_summary).
pub(crate) fn is_from_person(
    content: &Content,
    display_kind: Option<&str>,
) -> Result<bool, StoreError> {
    // Hermes gives each of its own messages a kind now.
    if !matches!(display_kind, None | Some("" | STEER)) || is_empty(content)? {
        return Ok(false);
    }
    let text = text_of(content);
    let text = strip(Wtf8::new(&*text));
    let is_request = INTERNAL
        .requests
        .iter()
        .any(|request| text == Wtf8::new(request.as_str()));
    let mut starts = INTERNAL.request_starts.iter();
    Ok(!is_request && !starts.any(|start| text.starts_with(start.as_str())))
}

/// Whether the message has only white space. A picture counts as something.
fn is_empty(content: &Content) -> Result<bool, StoreError> {
    let json = match content {
        Content::Empty => return Ok(true),
        Content::Text(text) => return Ok(is_blank(text.as_str())),
        Content::Bytes(_) => return Ok(false),
        Content::Json(json) => json,
    };
    if json.is_null() {
        return Ok(true);
    }
    if let Some(text) = json.to_text() {
        return Ok(is_blank(&text));
    }
    let Some(parts) = json.to_items() else {
        return Ok(false);
    };
    for part in parts {
        if !is_empty_part(&part)? {
            return Ok(false);
        }
    }
    Ok(true)
}

fn is_empty_part(part: &Json) -> Result<bool, StoreError> {
    if let Some(text) = part.to_text() {
        return Ok(is_blank(&text));
    }
    let Some(kind) = part.get("type") else {
        return Ok(false);
    };
    if let Some(kind) = kind.unhashable() {
        let error = format!("cannot use '{kind}' as a set element (unhashable type: '{kind}')");
        return Err(StoreError::WrongType(error));
    }
    let is_text = matches!(kind.as_str(), "\"text\"" | "\"input_text\"");
    let text = part.get("text").and_then(|text| text.to_text());
    Ok(is_text && text.is_some_and(|text| is_blank(&text)))
}
