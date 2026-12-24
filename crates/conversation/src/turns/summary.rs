//! The summary that takes the place of old messages, and which rows of `user` a person really wrote.

use std::sync::LazyLock;

use regex::Regex;
use serde_json::{Value, json};

use super::{
    content::{Message, all_text, drop_stale, field, has, is, part_text, with_text},
    texts::{
        BACKGROUND_PROCESS_NOTIFICATION_PREFIX, CODEX_ACK_CONTINUATION_NUDGE,
        CODEX_INCOMPLETE_NUDGE, COMPRESSION_CONTINUATION_USER_CONTENT, DEGENERATE_FINAL_NUDGE,
        DROPPED_TOOLCALL_NUDGE_CONTENT, EMPTY_TOOL_RESPONSE_NUDGE, HANDOFF_MARKER_PREFIX,
        HISTORICAL_SUMMARY_PREFIXES, HOOK_WAKE_PREFIX, INFLIGHT_TASK_REPLAY_HEADER,
        LEGACY_COMPRESSION_CONTINUATION_USER_CONTENT, LEGACY_LENGTH_CONTINUATION_NETWORK_STUB,
        LEGACY_SUMMARY_PREFIX, LENGTH_CONTINUATION_DROPPED_TOOLS_PREFIX,
        LENGTH_CONTINUATION_NETWORK_STUB, LENGTH_CONTINUATION_OUTPUT_LIMIT,
        MAX_ITERATIONS_SUMMARY_REQUEST, MERGED_PRIOR_CONTEXT_HEADER, MERGED_SUMMARY_DELIMITER,
        PRE_LLM_BLOCK_WITHHELD_PROMPT, SUMMARY_END_MARKER, SUMMARY_PREFIX, TODO_INJECTION_HEADER,
    },
};
use crate::{
    python::{is_space, strip},
    rules::{HermesError, values::is_true},
};

const IS_SUMMARY: &str = "_compressed_summary";
const HAS_USER_TURN: &str = "_compressed_summary_has_user_turn";
const IS_MICRO: &str = "_micro_compact_marker";
pub(super) const IS_STORED: &str = "_db_persisted";
const RESTATEMENT: &str = "compaction_inflight_task_restatement";

fn left(text: &str) -> &str {
    text.trim_start_matches(is_space)
}

/// How a content has a summary in it.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum Kind {
    /// The whole message is a summary.
    Standalone,
    /// Older text of a person is before the summary.
    Merged,
}

impl Kind {
    pub(crate) const fn word(self) -> &'static str {
        match self {
            Self::Standalone => "standalone",
            Self::Merged => "merged",
        }
    }
}

pub(crate) fn starts_with_prefix(text: &str, is_reworded: bool) -> bool {
    let mut known = [SUMMARY_PREFIX, LEGACY_SUMMARY_PREFIX]
        .iter()
        .chain(&HISTORICAL_SUMMARY_PREFIXES);
    known.any(|prefix| text.starts_with(prefix)) || is_reworded && is_reworded_head(text)
}

/// Whether the model wrote the summary again in other words. The first line alone is not enough, because an answer can
/// quote it.
pub(crate) fn is_reworded_head(text: &str) -> bool {
    static TASK: LazyLock<Regex> = LazyLock::new(|| {
        crate::python::pattern(r"(?m)^(?:## Historical Task Snapshot|## Active Task)\s*\n")
    });
    let Some(rest) = text.strip_prefix(HANDOFF_MARKER_PREFIX) else {
        return false;
    };
    let start = crate::python::first_letters(rest, 400).to_lowercase();
    (start.contains("compacted") || start.contains("handoff")) && TASK.is_match(text)
}

pub(crate) fn kind_of(content: &Value, is_reworded: bool) -> Option<Kind> {
    let text = all_text(content);
    let text = left(&text);
    let (text, kind) = match text.split_once(MERGED_SUMMARY_DELIMITER) {
        Some((_, after)) => (left(after), Kind::Merged),
        None => (text, Kind::Standalone),
    };
    starts_with_prefix(text, is_reworded).then_some(kind)
}

/// Only a finished answer of the agent can be a summary in other words.
pub(crate) fn can_be_reworded(message: &Message) -> bool {
    is(message, "role", "assistant") && !has(message, "tool_calls")
}

pub(crate) fn is_summary(message: &Message) -> bool {
    has(message, IS_SUMMARY)
        || kind_of(field(message, "content"), can_be_reworded(message)).is_some()
}

/// A row of `user` that Hermes wrote for the model.
pub(crate) fn is_synthetic(message: &Message) -> bool {
    if !is(message, "role", "user") {
        return false;
    }
    let text = all_text(field(message, "content"));
    let text = strip(&text);
    let whole = [
        COMPRESSION_CONTINUATION_USER_CONTENT,
        LEGACY_COMPRESSION_CONTINUATION_USER_CONTENT,
        MAX_ITERATIONS_SUMMARY_REQUEST,
        CODEX_INCOMPLETE_NUDGE,
        CODEX_ACK_CONTINUATION_NUDGE,
        DEGENERATE_FINAL_NUDGE,
        DROPPED_TOOLCALL_NUDGE_CONTENT,
        EMPTY_TOOL_RESPONSE_NUDGE,
        LENGTH_CONTINUATION_NETWORK_STUB,
        LEGACY_LENGTH_CONTINUATION_NETWORK_STUB,
        LENGTH_CONTINUATION_OUTPUT_LIMIT,
    ];
    let starts = [
        BACKGROUND_PROCESS_NOTIFICATION_PREFIX,
        HOOK_WAKE_PREFIX,
        LENGTH_CONTINUATION_DROPPED_TOOLS_PREFIX,
    ];
    is_summary(message)
        || whole.contains(&text)
        || starts.iter().any(|start| text.starts_with(start))
        || text
            .strip_prefix(TODO_INJECTION_HEADER)
            .is_some_and(|rest| rest.starts_with('\n'))
}

pub(crate) fn is_blank_turn(message: &Message) -> bool {
    if !is(message, "role", "user") || is_summary(message) {
        return false;
    }
    match field(message, "content") {
        Value::Null => true,
        Value::String(text) => strip(text).is_empty(),
        Value::Array(parts) => parts.iter().all(|part| match part {
            Value::String(text) => strip(text).is_empty(),
            part if part["type"] == "text" || part["type"] == "input_text" => part["text"]
                .as_str()
                .is_some_and(|text| strip(text).is_empty()),
            _ => false,
        }),
        _ => false,
    }
}

/// Whether a person wrote something in this row. A `/steer` has a kind of its own, but a person wrote it.
pub(crate) fn is_actionable(message: &Message) -> bool {
    is(message, "role", "user")
        && (!has(message, "display_kind") || is(message, "display_kind", "steer"))
        && !is_summary(message)
        && !is_blank_turn(message)
}

pub(crate) fn is_real(message: &Message) -> bool {
    is_actionable(message) && !is_synthetic(message)
}

/// The text of a person that is in one message with a summary. Without one there is `None`. A message without a
/// summary stays as it is.
pub(crate) fn without_summary(message: &Message) -> Option<Message> {
    if !is_summary(message) {
        return Some(message.clone());
    }
    let content = match field(message, "content") {
        Value::String(content) => {
            let prior = if let Some((before, _)) = content.split_once(MERGED_SUMMARY_DELIMITER) {
                let before = strip(before);
                before
                    .strip_prefix(MERGED_PRIOR_CONTEXT_HEADER)
                    .map_or(before, left)
            } else {
                content
                    .split_once(SUMMARY_END_MARKER)
                    .map_or("", |(_, after)| left(after))
            };
            (!prior.is_empty()).then(|| Value::from(prior))
        }
        Value::Array(parts) => {
            let parts = parts_before(parts).unwrap_or_else(|| parts_after(parts));
            (!parts.is_empty()).then(|| parts.into())
        }
        _ => None,
    };
    let mut message = message.clone();
    message.insert("content".to_owned(), content?);
    message.shift_remove(IS_SUMMARY);
    Some(message)
}

/// The parts before a summary, if the mark for it is there.
fn parts_before(parts: &[Value]) -> Option<Vec<Value>> {
    let mark =
        |part: &Value| part_text(part).is_some_and(|text| text.contains(MERGED_SUMMARY_DELIMITER));
    let place = parts.iter().position(mark)?;
    let mut prior = parts[..place].to_vec();
    let text = part_text(&parts[place]).unwrap_or_default();
    let before = text
        .split(MERGED_SUMMARY_DELIMITER)
        .next()
        .unwrap_or_default();
    if !strip(before).is_empty() {
        prior.push(with_text(&parts[place], before));
    }
    let head = |part: &Value| {
        Some(
            left(part_text(part)?)
                .strip_prefix(MERGED_PRIOR_CONTEXT_HEADER)?
                .to_owned(),
        )
    };
    if let Some((index, rest)) = prior
        .iter()
        .enumerate()
        .find_map(|(index, part)| Some((index, head(part)?)))
    {
        match left(&rest) {
            "" => drop(prior.remove(index)),
            rest => prior[index] = with_text(&prior[index], rest),
        }
    }
    Some(prior)
}

/// The parts after the end of a summary, for the older form.
fn parts_after(parts: &[Value]) -> Vec<Value> {
    let rest = |part| {
        part_text(part)?
            .split_once(SUMMARY_END_MARKER)
            .map(|(_, rest)| left(rest))
    };
    let place = parts
        .iter()
        .enumerate()
        .find_map(|(index, part)| Some((index, rest(part)?)));
    let Some((index, rest)) = place else {
        return Vec::new();
    };
    let first = (!rest.is_empty()).then(|| with_text(&parts[index], rest));
    first
        .into_iter()
        .chain(parts[index + 1..].iter().cloned())
        .collect()
}

/// Only the summary of a content, never a picture of a person.
fn only_summary(content: &Value) -> Value {
    let to_end = |text: &str| match text.split_once(SUMMARY_END_MARKER) {
        Some((before, _)) => format!("{before}{SUMMARY_END_MARKER}"),
        None => text.to_owned(),
    };
    let parts = match content {
        Value::String(text) => {
            let after = text
                .split_once(MERGED_SUMMARY_DELIMITER)
                .map(|(_, after)| left(after));
            return to_end(after.unwrap_or(text)).into();
        }
        Value::Array(parts) => parts,
        other => return other.clone(),
    };
    for part in parts {
        let after = part_text(part).and_then(|text| text.split_once(MERGED_SUMMARY_DELIMITER));
        if let Some((_, after)) = after {
            let text = to_end(left(after));
            return if text.is_empty() {
                json!([])
            } else {
                json!([with_text(part, &text)])
            };
        }
    }
    let mut found = Vec::new();
    for part in parts {
        let Some(text) = part_text(part) else {
            continue;
        };
        if text.contains(SUMMARY_END_MARKER) {
            found.push(with_text(part, &to_end(text)));
            break;
        }
        found.push(part.clone());
    }
    found.into()
}

/// Splits a row into the summary and into what a person wrote. Each of them can be missing.
pub(crate) fn split(message: &Message) -> (Option<Message>, Option<Message>) {
    if !is(message, "role", "user") {
        return (None, None);
    }
    let kind = field(message, "display_kind");
    let is_summary = is_summary(message);
    let summary = is_summary.then(|| summary_row(message));
    let own = if is_summary {
        // `hidden` was the kind of an older summary. It does not hide what a person wrote in it.
        let can_have = !is_true(kind) || kind == "hidden";
        can_have.then(|| without_summary(message)).flatten()
    } else {
        let is_own = !is_true(kind) || kind == "steer";
        is_own.then(|| message.clone())
    };
    let Some(mut own) = own else {
        return (summary, None);
    };
    for name in [
        IS_SUMMARY,
        HAS_USER_TURN,
        IS_MICRO,
        IS_STORED,
        "display_kind",
        "display_metadata",
    ] {
        own.shift_remove(name);
    }
    if is_summary {
        own.shift_remove("_row_id");
    }
    if let Some(reactions) = field(message, "display_metadata").get("reactions") {
        own.insert(
            "display_metadata".to_owned(),
            json!({"reactions": reactions}),
        );
    }
    drop_stale(&mut own);
    let own = is_real(&own).then_some(own);
    (summary, own)
}

fn summary_row(message: &Message) -> Message {
    let mut row = Message::new();
    row.insert("role".to_owned(), "user".into());
    row.insert(
        "content".to_owned(),
        only_summary(field(message, "content")),
    );
    row.insert(IS_SUMMARY.to_owned(), true.into());
    row.insert("display_kind".to_owned(), "hidden".into());
    if let Some(has_turn) = message.get(HAS_USER_TURN) {
        row.insert(HAS_USER_TURN.to_owned(), is_true(has_turn).into());
    }
    if has(message, IS_MICRO) {
        row.insert(IS_MICRO.to_owned(), true.into());
    }
    if let Some(time) = message.get("timestamp").filter(|time| !time.is_null()) {
        row.insert("timestamp".to_owned(), time.clone());
    }
    drop_stale(&mut row);
    row
}

pub(crate) fn own_view(message: &Value) -> Option<Message> {
    split(message.as_object()?).1
}

/// The text that a person typed in a turn that a hook stopped.
pub(crate) fn withheld(message: &Message) -> Option<&str> {
    field(message, "display_metadata")["withheld_prompt"].as_str()
}

/// Puts what a person typed in the place of the note about a stopped turn.
pub(crate) fn typed_content(content: &Value, message: &Message) -> Value {
    let Some(typed) = withheld(message) else {
        return content.clone();
    };
    let own = |text: &str| text.replace(PRE_LLM_BLOCK_WITHHELD_PROMPT, typed);
    match content {
        Value::String(text) => own(text).into(),
        Value::Array(parts) => {
            let part = |part: &Value| match part["text"].as_str() {
                Some(text) => with_text(part, &own(text)),
                None => part.clone(),
            };
            parts.iter().map(part).collect::<Vec<_>>().into()
        }
        other => other.clone(),
    }
}

/// The history before a turn, and the turn as a person wrote it. A summary in the same row stays in the history.
pub(crate) fn before(messages: &[Value], index: i64) -> Result<(Vec<Value>, Message), HermesError> {
    let wrong = |class, text| HermesError::new(class, text);
    let place = usize::try_from(index)
        .ok()
        .filter(|index| *index < messages.len());
    let place = place.ok_or_else(|| {
        wrong(
            "builtins:IndexError",
            "user turn index is outside the transcript",
        )
    })?;
    let empty = Message::new();
    let message = messages[place].as_object().unwrap_or(&empty);
    let (summary, own) = split(message);
    let mut own = own.ok_or_else(|| {
        wrong(
            "builtins:ValueError",
            "selected row is not a user-originated turn",
        )
    })?;
    let content = typed_content(field(&own, "content"), message);
    own.insert("content".to_owned(), content);
    let history = messages[..place]
        .iter()
        .cloned()
        .chain(summary.map(Value::Object));
    Ok((history.collect(), own))
}

/// The text to send again, or an error before anything changes.
pub(crate) fn text_to_retry(content: &Value) -> Result<String, HermesError> {
    let wrong = |text: &str| HermesError::new("builtins:ValueError", text);
    let parts = match content {
        Value::String(_) => std::slice::from_ref(content),
        Value::Array(parts) => parts,
        _ => return Err(wrong("retry does not support non-text content")),
    };
    let mut text = String::new();
    for part in parts {
        if let Value::String(part) = part {
            text += part;
            continue;
        }
        let fields = part
            .as_object()
            .ok_or_else(|| wrong("retry does not support non-text content"))?;
        if !matches!(
            part["type"].as_str(),
            Some("text" | "input_text" | "output_text")
        ) {
            return Err(wrong(
                "retry does not support media or unknown content parts",
            ));
        }
        if fields.keys().any(|name| name != "type" && name != "text") {
            return Err(wrong(
                "retry cannot losslessly flatten annotated text parts",
            ));
        }
        let part = part["text"].as_str();
        text += part.ok_or_else(|| wrong("retry text parts must contain text"))?;
    }
    if strip(&text).is_empty() {
        return Err(wrong("retry found no text to send"));
    }
    Ok(text)
}

/// Whether the text after the last end mark is the request that still runs.
pub(crate) fn repeats_request(message: &Message) -> bool {
    if !is_summary(message) {
        return false;
    }
    let text = all_text(field(message, "content"));
    let rest = text
        .rsplit_once(SUMMARY_END_MARKER)
        .map(|(_, rest)| left(rest));
    let request = rest.and_then(|rest| rest.strip_prefix(INFLIGHT_TASK_REPLAY_HEADER));
    request.is_some_and(|request| !strip(request).is_empty())
}

fn opens_with_frame(content: &Value) -> bool {
    left(&all_text(content)).starts_with(INFLIGHT_TASK_REPLAY_HEADER)
}

/// Whether a chat shows this row as the copy of a request that is not finished.
pub(crate) fn is_restated(message: &Message) -> bool {
    if is_summary(message) {
        return without_summary(message)
            .is_some_and(|own| opens_with_frame(field(&own, "content")));
    }
    is(message, "role", "user")
        && (field(message, "display_metadata")[RESTATEMENT] == true
            || opens_with_frame(field(message, "content")))
}

/// Changes the first text of a content with `cut`. A part that has no text then goes away.
fn cut_first(content: &Value, cut: impl Fn(&str) -> Option<String>) -> Value {
    match content {
        Value::String(text) => cut(text).map_or_else(|| content.clone(), Value::from),
        Value::Array(parts) => {
            let is_text =
                |part: &Value| part_text(part).is_some_and(|text| !strip(text).is_empty());
            let Some(index) = parts.iter().position(is_text) else {
                return content.clone();
            };
            let Some(rest) = part_text(&parts[index]).and_then(cut) else {
                return content.clone();
            };
            let mut parts = parts.clone();
            if strip(&rest).is_empty() {
                parts.remove(index);
            } else {
                parts[index] = with_text(&parts[index], &rest);
            }
            parts.into()
        }
        other => other.clone(),
    }
}

/// The content without the note that the request still runs. The request itself keeps its spaces.
pub(crate) fn without_frame(content: &Value) -> Value {
    cut_first(content, |text| {
        let rest = left(text).strip_prefix(INFLIGHT_TASK_REPLAY_HEADER)?;
        Some(rest.strip_prefix('\n').unwrap_or(rest).to_owned())
    })
}

/// The content without the note for the model that an older version put before the text of a person.
pub(crate) fn without_continuation(content: &Value) -> Value {
    cut_first(content, |text| {
        let notes = [
            COMPRESSION_CONTINUATION_USER_CONTENT,
            LEGACY_COMPRESSION_CONTINUATION_USER_CONTENT,
        ];
        let mut rests = notes
            .iter()
            .filter_map(|note| left(text).strip_prefix(note));
        let rest = rests.find(|rest| rest.starts_with('\n'))?;
        Some(rest.trim_start_matches('\n').to_owned())
    })
}

/// A row as a chat shows it, without the texts for the model before what a person sent.
pub(crate) fn shown(message: &Message, mut shown: Message) -> Message {
    let mut change = |change: fn(&Value) -> Value| {
        let content = change(field(&shown, "content"));
        shown.insert("content".to_owned(), content);
    };
    if is_restated(message) {
        change(without_frame);
    }
    if is(message, "role", "user") {
        change(without_continuation);
    }
    shown
}

pub(crate) fn is_continuation(message: &Message) -> bool {
    let text = all_text(field(message, "content"));
    let notes = [
        COMPRESSION_CONTINUATION_USER_CONTENT,
        LEGACY_COMPRESSION_CONTINUATION_USER_CONTENT,
    ];
    is(message, "role", "user") && notes.contains(&strip(&text))
}

/// A row for a person, or `None` for one that only the model reads.
pub(crate) fn for_display(message: &Message) -> Option<Message> {
    if is_continuation(message) {
        return None;
    }
    if !is_summary(message) {
        return Some(shown(message, message.clone()));
    }
    let mut row = shown(message, without_summary(message)?);
    let inner = [
        "tool_calls",
        "finish_reason",
        "reasoning",
        "reasoning_content",
        "reasoning_details",
        "codex_reasoning_items",
        "codex_message_items",
    ];
    for name in inner {
        row.shift_remove(name);
    }
    // A question that the model refused stays marked.
    if !is(&row, "display_kind", "content_refused") {
        row.shift_remove("display_kind");
    }
    Some(row)
}

/// The words of a person in a `/steer`.
pub(crate) fn steer_text(text: &str) -> Option<String> {
    use super::texts::{STEER_MARKER_CLOSE, STEER_MARKER_LEAD, STEER_MARKER_OPEN};

    let rest = match text.split_once(STEER_MARKER_OPEN) {
        Some((_, rest)) => rest,
        None => {
            let (_, rest) = text.split_once(STEER_MARKER_LEAD)?;
            rest.split_once('\n').map_or(rest, |(_, rest)| rest)
        }
    };
    let (words, _) = rest.split_once(STEER_MARKER_CLOSE)?;
    let words = strip(words);
    (!words.is_empty()).then(|| words.to_owned())
}
