//! What makes two rows the same message for a person.
//!
//! When Hermes makes a chat shorter, it copies messages. A list for a person shows each message one time, so Hermes
//! stores a check sum of the values that a copy keeps.

use std::borrow::Cow;

use ferrmes_types::{Content, MessageDetails, Role, Timestamp, ToolCallId, Wtf8, Wtf8Buf};
use rusqlite::types::Value as Cell;
use sha2::{Digest, Sha256};

use super::{Fields, links::call_id};
use crate::hermes_format::{
    content_repr,
    repr::{float_repr, str_or_none_repr, str_repr, tuple_repr},
    strip,
};

/// The kind of a message that a person sent into a running turn.
const STEER: &str = "steer";
const SUMMARY_PREFIXES: [&str; 2] = [
    "[CONTEXT COMPACTION — REFERENCE ONLY]",
    "[CONTEXT SUMMARY]:",
];
const SUMMARY_END: &str =
    "--- END OF CONTEXT SUMMARY — respond to the message below, not the summary above ---";
const SUMMARY_DELIMITER: &str = "[END OF PRIOR CONTEXT — COMPACTION SUMMARY BELOW]";

/// The check sum of a message, or nothing if this package does not know the rule for it.
///
/// Two kinds of messages have a rule of their own, which belongs to the parts of the port that write them: the summary
/// of a chat that Hermes made shorter, together with the last request, and a message into a running turn with its own
/// text for the model. Hermes fills a missing check sum when it needs it.
pub(super) fn display_identity(
    fields: Fields<'_>,
    details: &MessageDetails,
    content: &Cell,
    tool_calls: Option<&str>,
    timestamp: Timestamp,
) -> Option<[u8; 32]> {
    if *fields.role == Role::User && has_own_rule(details, fields.content) {
        return None;
    }
    let (content, tool_calls) = match call_ids(fields) {
        Some(ids) => (str_or_none_repr::<str>(None), tuple_repr(&ids)),
        None => (
            content_repr(fields.content, content),
            str_or_none_repr(tool_calls),
        ),
    };
    let identity = tuple_repr(&[
        str_repr(fields.role.as_str()),
        content,
        float_repr(timestamp.as_secs_f64()),
        str_or_none_repr(fields.call_id.map(ToolCallId::as_wtf8)),
        tool_calls,
        str_or_none_repr(fields.tool_name),
    ]);
    Some(Sha256::digest(identity).into())
}

fn has_own_rule(details: &MessageDetails, content: &Content) -> bool {
    let is_steer = details.display_kind.as_deref() == Some(STEER) && details.api_content.is_some();
    is_steer || has_summary_request(content)
}

fn has_summary_request(content: &Content) -> bool {
    let text = match content {
        Content::Text(text) => Cow::Borrowed(text.as_str()),
        Content::Json(json) => {
            let parts = json.to_items().unwrap_or_default();
            let texts = parts
                .iter()
                .filter_map(|part| part.to_text().or_else(|| part.get("text")?.to_text()))
                .filter(|text| !text.is_empty())
                .map(Wtf8Buf::into_string_lossy);
            Cow::Owned(texts.collect::<Vec<_>>().join("\n"))
        }
        Content::Empty | Content::Bytes(_) => return false,
    };
    let starts_handoff = |text: &str| {
        SUMMARY_PREFIXES
            .iter()
            .any(|prefix| strip(Wtf8::new(text)).starts_with(prefix))
    };
    (starts_handoff(&text) && text.contains(SUMMARY_END))
        || text
            .split_once(SUMMARY_DELIMITER)
            .is_some_and(|(_, after)| starts_handoff(after))
}

/// The ids of the calls in an answer, if each call has one. They count in place of the calls and the content, because
/// Hermes can cut the arguments of a call in a copy.
fn call_ids(fields: Fields<'_>) -> Option<Vec<String>> {
    if *fields.role != Role::Assistant || fields.tool_calls.is_empty() {
        return None;
    }
    let ids = fields.tool_calls.iter().map(call_id);
    ids.map(|id| Some(str_repr(&id?))).collect()
}
