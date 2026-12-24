//! What makes two rows the same message for a person.
//!
//! When Hermes makes a chat shorter, it copies messages. A list for a person shows each message one time, so Hermes
//! stores a check sum of the values that a copy keeps.

use rusqlite::types::Value as Cell;
use serde_json::Value;
use sha2::{Digest, Sha256};

use crate::{
    NewMessage, Role,
    python::{float_repr, str_repr, tuple_repr},
    tool_calls::call_id,
};

/// The kind of a message that a person sent into a running turn.
const STEER: &str = "steer";
/// Hermes puts these texts around the summary of a chat that it made shorter. Both are only the ASCII end of the
/// line, because JSON writes the other letters in another way.
const SUMMARY_MARKS: [&str; 2] = ["--- END OF CONTEXT SUMMARY", "COMPACTION SUMMARY BELOW]"];

/// The check sum of a message, or nothing if this package does not know the rule for it.
///
/// Two kinds of messages have a rule of their own, which belongs to the parts of the port that write them: the summary
/// of a chat that Hermes made shorter, together with the last request, and a message into a running turn with its own
/// text for the model. Hermes fills a missing check sum when it needs it.
pub(crate) fn display_identity(
    message: &NewMessage,
    content: &Cell,
    tool_calls: Option<&str>,
    timestamp: f64,
) -> Option<[u8; 32]> {
    if message.role == Role::USER && has_own_rule(message, content) {
        return None;
    }
    let text = |text: Option<&str>| text.map_or_else(|| "None".to_owned(), str_repr);
    let time = float_repr(timestamp);
    let call = text(message.tool_call_id.as_deref());
    let tool = text(message.tool_name.as_deref());
    // Hermes can cut the arguments of a call in a copy. So the ids of the calls count, if each call has one.
    let ids: Option<Vec<_>> = message.tool_calls.iter().map(call_id).collect();
    let values = match ids {
        Some(ids) if message.role == Role::ASSISTANT && !ids.is_empty() => {
            let ids = ids.into_iter().map(str_repr).collect::<Vec<_>>();
            let content = "None".to_owned();
            vec![
                str_repr(message.role.as_str()),
                content,
                time,
                call,
                tuple_repr(&ids),
                tool,
            ]
        }
        _ => vec![
            str_repr(message.role.as_str()),
            content_repr(&message.content, content),
            time,
            call,
            text(tool_calls),
            tool,
        ],
    };
    Some(Sha256::digest(tuple_repr(&values)).into())
}

fn has_own_rule(message: &NewMessage, content: &Cell) -> bool {
    let is_steer = message.display_kind.as_deref() == Some(STEER) && message.api_content.is_some();
    let has_summary = matches!(content, Cell::Text(text)
        if SUMMARY_MARKS.iter().any(|mark| text.contains(mark)));
    is_steer || has_summary
}

fn content_repr(content: &Value, stored: &Cell) -> String {
    match (content, stored) {
        (Value::Bool(true), _) => "True".to_owned(),
        (Value::Bool(false), _) => "False".to_owned(),
        (_, Cell::Text(text)) => str_repr(text),
        (_, Cell::Integer(number)) => number.to_string(),
        (_, Cell::Real(number)) => float_repr(*number),
        (_, Cell::Null | Cell::Blob(_)) => "None".to_owned(),
    }
}
