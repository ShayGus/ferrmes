//! A message as a program shows it: without the texts that Hermes wrote only for the model.
//!
//! The rules and the texts are those of `session_rules/turns.py` and `agent/compaction_display.py` of Hermes (MIT, see
//! `test-kit/HERMES-LICENSE`).

use ferrmes_types::{Content, Json, JsonObject, Wtf8, Wtf8Buf};

use super::{
    author::{is_paraphrased_summary, is_summary, text_of, text_of_part},
    identity::{left_strip, unwrap, with_text},
};
use crate::hermes_format::{is_blank, json::is_truthy, strip};

/// Stands before the copy of a request that was not finished when Hermes made the chat shorter.
pub(super) const IN_PROGRESS: &str = "[STILL IN PROGRESS — this is the active request, restated after the compaction boundary because it was not finished yet. Continue it; do not start over.]";
/// The mark of such a copy in the display metadata.
pub(super) const RESTATED: &str = "compaction_inflight_task_restatement";
/// Hermes wrote one of these as the user, so that the model went on.
const GO_ON: [&str; 2] = [
    "Continue from the compressed conversation context above. This marker exists because no human user turn was available.",
    "Continue from the compressed conversation context above. This marker exists because the compacted transcript contained no preserved user turn.",
];
/// What the model did before the summary, and no part of the words that stay.
const INTERNAL: [&str; 7] = [
    "tool_calls",
    "finish_reason",
    "reasoning",
    "reasoning_content",
    "reasoning_details",
    "codex_reasoning_items",
    "codex_message_items",
];
/// What stays of a note about the gateway itself.
const DIAGNOSTIC: [&str; 5] = ["id", "session_id", "role", "timestamp", "display_kind"];
const SHOWN: [&str; 16] = [
    "id",
    "session_id",
    "role",
    "content",
    "tool_call_id",
    "tool_calls",
    "tool_name",
    "timestamp",
    "token_count",
    "finish_reason",
    "reasoning",
    "reasoning_content",
    "display_kind",
    "content_truncated",
    "content_bytes",
    "content_chars",
];

/// The part of a message that the two questions about it need.
pub(super) struct Said<'a> {
    pub(super) role: &'a str,
    pub(super) content: &'a Content,
    pub(super) has_calls: bool,
    /// The row has the mark of a summary.
    pub(super) is_summary: bool,
    pub(super) is_restated: bool,
}

impl Said<'_> {
    /// A model can repeat the summary in its own words. A person who pastes one stays a person.
    fn is_summary(&self) -> bool {
        self.is_summary
            || is_summary(self.content)
            || (self.role == "assistant" && !self.has_calls && is_paraphrased_summary(self.content))
    }

    /// Whether this is a second copy of a request.
    pub(super) fn is_restatement(&self) -> bool {
        if self.is_summary() {
            return unwrap(self.content).is_some_and(|shown| starts_in_progress(&shown));
        }
        self.role == "user" && (self.is_restated || starts_in_progress(self.content))
    }
}

/// What the API gives of a message: the values that a program may see. The summary of a shorter chat is an empty hidden
/// message, so that the ids stay.
#[must_use]
pub fn client_message(message: &JsonObject) -> JsonObject {
    let shown = if is_diagnostic(message) {
        let kept = message
            .iter()
            .filter(|(name, _)| DIAGNOSTIC.iter().any(|kept| *name == Wtf8::new(kept)))
            .map(|(name, value)| (name.to_owned(), value.clone()));
        let mut shown: JsonObject = kept.collect();
        shown.insert("content", "".into());
        shown
    } else {
        shown(message).unwrap_or_else(|| {
            let mut hidden = without_internal(message.clone());
            hidden.insert("content", "".into());
            hidden.insert("display_kind", "hidden".into());
            hidden
        })
    };
    SHOWN
        .into_iter()
        .filter_map(|name| Some((Wtf8Buf::from(name), shown.get(name)?.clone())))
        .collect()
}

fn is_diagnostic(message: &JsonObject) -> bool {
    let is = |value: Option<&Json>, text: &str| value.is_some_and(|value| *value == text.into());
    is(message.get("display_kind"), "hidden")
        && is(
            message
                .get("display_metadata")
                .and_then(|metadata| metadata.get("notification_category"))
                .as_ref(),
            "diagnostic",
        )
}

fn without_internal(mut message: JsonObject) -> JsonObject {
    for name in INTERNAL {
        message.remove(name);
    }
    message
}

/// `None` for a message that only the model reads.
fn shown(message: &JsonObject) -> Option<JsonObject> {
    let text = |name| message.get(name).and_then(Json::to_text);
    let content = message
        .get("content")
        .cloned()
        .map_or(Content::Empty, Content::from);
    let role = text("role")
        .unwrap_or_default()
        .to_string_lossy()
        .into_owned();
    let is_from_user = role == "user";
    if is_from_user && is_go_on(&content) {
        return None;
    }
    let said = Said {
        role: &role,
        content: &content,
        has_calls: message.get("tool_calls").is_some_and(is_truthy),
        is_summary: message.get("_compressed_summary").is_some_and(is_truthy),
        is_restated: message
            .get("display_metadata")
            .and_then(|metadata| metadata.get(RESTATED))
            == Some(true.into()),
    };
    let is_restatement = said.is_restatement();
    let (mut words, mut shown) = if said.is_summary() {
        let mut shown = without_internal(message.clone());
        if message.get("display_kind") != Some(&"content_refused".into()) {
            shown.remove("display_kind");
        }
        (unwrap(&content)?, shown)
    } else {
        (content, message.clone())
    };
    if is_restatement {
        words = cut(words, without_frame);
    }
    if is_from_user {
        words = cut(words, without_go_on);
    }
    shown.insert("content", words.into_json()?);
    Some(shown)
}

fn is_go_on(content: &Content) -> bool {
    let text = text_of(content);
    let text = strip(Wtf8::new(&*text));
    GO_ON.iter().any(|known| text == Wtf8::new(known))
}

fn starts_in_progress(content: &Content) -> bool {
    left_strip(Wtf8::new(&*text_of(content))).starts_with(IN_PROGRESS)
}

/// The request after the frame, with its own spaces.
fn without_frame(text: &Wtf8) -> Option<&Wtf8> {
    let text = left_strip(text).strip_prefix(IN_PROGRESS)?;
    Some(text.strip_prefix("\n").unwrap_or(text))
}

/// Older versions joined the mark and the next message.
fn without_go_on(text: &Wtf8) -> Option<&Wtf8> {
    let text = left_strip(text);
    GO_ON.iter().find_map(|mark| {
        let text = text.strip_prefix(*mark)?;
        text.starts_with("\n")
            .then(|| text.trim_start_matches(|point| point.is_char_and(|c| c == '\n')))
    })
}

/// Changes the first text that has something in it. A part without a text goes.
fn cut(content: Content, change: impl Fn(&Wtf8) -> Option<&Wtf8>) -> Content {
    let Content::Json(json) = &content else {
        return match &content {
            Content::Text(text) => match change(Wtf8::new(text.as_str())) {
                Some(text) => Json::from(text).into(),
                None => content,
            },
            _ => content,
        };
    };
    if let Some(text) = json.to_text() {
        return match change(&text) {
            Some(text) => Json::from(text).into(),
            None => content,
        };
    }
    let mut parts = json.to_items().unwrap_or_default();
    let first = parts.iter().enumerate().find_map(|(place, part)| {
        text_of_part(part)
            .filter(|text| !is_blank(text))
            .map(|text| (place, text))
    });
    let Some((place, text)) = first else {
        return content;
    };
    let Some(rest) = change(&text) else {
        return content;
    };
    if is_blank(rest) {
        parts.remove(place);
    } else {
        parts[place] = with_text(&parts[place], rest);
    }
    Content::Json(parts.into_iter().collect())
}
