//! What makes two rows the same message for a person.
//!
//! When Hermes makes a chat shorter, it copies messages. A list for a person shows each message one time, so Hermes
//! stores a check sum of the values that a copy keeps.

use ferrmes_types::{MessageDetails, Role, Timestamp, ToolCallId};
use rusqlite::types::Value as Cell;
use sha2::{Digest, Sha256};

use super::{Fields, links::call_id};
use crate::hermes_format::{
    content_repr,
    repr::{float_repr, str_or_none_repr, str_repr, tuple_repr},
};

/// The kind of a message that a person sent into a running turn.
const STEER: &str = "steer";
/// Hermes puts these texts around the summary of a chat that it made shorter. Both are only the ASCII end of the
/// line, because JSON writes the other characters in another way.
const SUMMARY_MARKS: [&str; 2] = ["--- END OF CONTEXT SUMMARY", "COMPACTION SUMMARY BELOW]"];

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
    if *fields.role == Role::User && has_own_rule(details, content) {
        return None;
    }
    let (content, tool_calls) = match call_ids(fields) {
        Some(ids) => (str_or_none_repr(None), tuple_repr(&ids)),
        None => (
            content_repr(fields.content, content),
            str_or_none_repr(tool_calls),
        ),
    };
    let identity = tuple_repr(&[
        str_repr(fields.role.as_str()),
        content,
        float_repr(timestamp.as_secs_f64()),
        str_or_none_repr(fields.call_id.map(ToolCallId::as_str)),
        tool_calls,
        str_or_none_repr(fields.tool_name),
    ]);
    Some(Sha256::digest(identity).into())
}

fn has_own_rule(details: &MessageDetails, content: &Cell) -> bool {
    let is_steer = details.display_kind.as_deref() == Some(STEER) && details.api_content.is_some();
    let has_summary = matches!(content, Cell::Text(text)
        if SUMMARY_MARKS.iter().any(|mark| text.contains(mark)));
    is_steer || has_summary
}

/// The ids of the calls in an answer, if each call has one. They count in place of the calls and the content, because
/// Hermes can cut the arguments of a call in a copy.
fn call_ids(fields: Fields<'_>) -> Option<Vec<String>> {
    if *fields.role != Role::Assistant || fields.tool_calls.is_empty() {
        return None;
    }
    let ids = fields.tool_calls.iter().map(call_id);
    ids.map(|id| id.map(str_repr)).collect()
}
