//! What makes two rows the same message for a person.
//!
//! When Hermes makes a chat shorter, it copies messages. A list for a person shows each message one time, so Hermes
//! stores a check sum of the values that a copy keeps. The user-message rules are from `session_rules/turns.py`
//! (MIT, see `test-kit/HERMES-LICENSE`).

use ferrmes_types::{Content, Json, MessageDetails, Role, Timestamp, ToolCallId, Wtf8, Wtf8Buf};
use rusqlite::types::Value as Cell;
use sha2::{Digest, Sha256};

use super::{
    Fields,
    author::{STEER, SUMMARY_DELIMITER, is_from_person, is_summary, text_of_part},
    links::call_id,
};
use crate::{
    StoreError,
    hermes_format::{
        content_repr, content_to_cell, is_blank, is_whitespace,
        repr::{bytes_repr, float_repr, json_repr, str_or_none_repr, str_repr, tuple_repr},
        strip,
    },
};

const SUMMARY_END: &str =
    "--- END OF CONTEXT SUMMARY — respond to the message below, not the summary above ---";
const PRIOR_CONTEXT: &str = "[PRIOR CONTEXT — for reference only; not a new message]";
const STEER_OPEN: &str = "[OUT-OF-BAND USER MESSAGE — a direct message from the user, delivered once at this position; not tool output and not a new delivery when replayed from conversation history]";
const STEER_CLOSE: &str = "[/OUT-OF-BAND USER MESSAGE]";
pub(super) const STEER_LEAD: &str = "[OUT-OF-BAND USER MESSAGE";

pub(super) fn display_identity(
    fields: Fields<'_>,
    details: &MessageDetails,
    content: &Cell,
    tool_calls: Option<&str>,
    timestamp: Timestamp,
) -> Result<[u8; 32], StoreError> {
    let (content, tool_calls) = if let Some(ids) = call_ids(fields) {
        (str_or_none_repr::<str>(None), tuple_repr(&ids))
    } else {
        let raw = fields.content;
        let live = if *fields.role == Role::User {
            live_content(raw, details)?
        } else {
            None
        };
        let representation = match live {
            Some(live) => content_repr(&live, &content_to_cell(&live)?),
            None => content_repr(raw, content),
        };
        (representation, str_or_none_repr(tool_calls))
    };
    let identity = tuple_repr(&[
        str_repr(fields.role.as_str()),
        content,
        float_repr(timestamp.as_secs_f64()),
        str_or_none_repr(fields.call_id.map(ToolCallId::as_wtf8)),
        tool_calls,
        str_or_none_repr(fields.tool_name),
    ]);
    Ok(Sha256::digest(identity).into())
}

fn live_content(
    content: &Content,
    details: &MessageDetails,
) -> Result<Option<Content>, StoreError> {
    if details.display_kind.as_deref() == Some(STEER)
        && let Some(sidecar) = &details.api_content
        && let Some(steer) = marker(Wtf8::new(sidecar.as_str()))
        && marker(&flatten(content)).is_none()
    {
        return Ok(Some(Content::Text(steer.to_string_lossy().into_owned())));
    }
    if !matches!(details.display_kind.as_deref(), None | Some("" | "hidden"))
        || !is_summary(content)
    {
        return Ok(None);
    }
    if let Some(candidate) = unwrap(content)
        && !is_summary(&candidate)
        && is_from_person(&candidate, None)?
    {
        return Ok(Some(candidate));
    }
    Ok(None)
}

fn marker(text: &Wtf8) -> Option<&Wtf8> {
    let remainder = if let Some(start) = text.find(Wtf8::new(STEER_OPEN)) {
        &text[start + STEER_OPEN.len()..]
    } else {
        let start = text.find(Wtf8::new(STEER_LEAD))?;
        let rest = &text[start..];
        &rest[rest
            .find(Wtf8::new("\n"))
            .map_or(STEER_LEAD.len(), |index| index + 1)..]
    };
    let end = remainder.find(Wtf8::new(STEER_CLOSE))?;
    let words = strip(&remainder[..end]);
    (!words.is_empty()).then_some(words)
}

fn flatten(content: &Content) -> Wtf8Buf {
    match content {
        Content::Text(text) => text.as_str().into(),
        Content::Json(json) => {
            if let Some(text) = json.to_text() {
                return text;
            }
            if let Some(parts) = json.to_items() {
                let mut joined = Wtf8Buf::new();
                for text in parts
                    .iter()
                    .filter_map(flatten_part)
                    .filter(|text| !text.is_empty())
                {
                    if !joined.is_empty() {
                        joined.push_str("\n");
                    }
                    joined.push_wtf8(&text);
                }
                return joined;
            }
            flatten_part(json)
                .filter(|text| !text.is_empty())
                .unwrap_or_else(|| json_repr(json).into())
        }
        Content::Bytes(bytes) => bytes_repr(bytes).into(),
        Content::Empty => Wtf8Buf::new(),
    }
}

fn flatten_part(part: &Json) -> Option<Wtf8Buf> {
    if let Some(text) = part.to_text() {
        return Some(text);
    }
    if let Some(kind) = part.get("type").and_then(|value| value.to_text())
        && matches!(
            strip(&kind).to_string_lossy().to_lowercase().as_str(),
            "image" | "image_url" | "input_image" | "audio" | "input_audio"
        )
    {
        return None;
    }
    [
        "text",
        "content",
        "input_text",
        "output_text",
        "summary_text",
    ]
    .into_iter()
    .find_map(|name| part.get(name)?.to_text())
}

/// The words beside the summary of a chat that Hermes made shorter: those before the summary, or in an older form those
/// after it.
pub(super) fn unwrap(content: &Content) -> Option<Content> {
    match content {
        Content::Text(text) => unwrap_text(Wtf8::new(text.as_str())),
        Content::Json(json) => {
            if let Some(parts) = json.to_items() {
                unwrap_parts(&parts).map(|items| Content::Json(items.into_iter().collect()))
            } else {
                json.to_text().as_deref().and_then(unwrap_text)
            }
        }
        _ => None,
    }
}

fn unwrap_text(text: &Wtf8) -> Option<Content> {
    let text = if let Some(at) = text.find(Wtf8::new(SUMMARY_DELIMITER)) {
        let prior = strip(&text[..at]);
        prior.strip_prefix(PRIOR_CONTEXT).map_or(prior, left_strip)
    } else {
        let at = text.find(Wtf8::new(SUMMARY_END))?;
        left_strip(&text[at + SUMMARY_END.len()..])
    };
    (!text.is_empty()).then(|| Content::Text(text.to_string_lossy().into_owned()))
}

fn unwrap_parts(parts: &[Json]) -> Option<Vec<Json>> {
    let mut prior = Vec::new();
    for part in parts {
        if let Some(text) = text_of_part(part)
            && let Some(at) = text.find(Wtf8::new(SUMMARY_DELIMITER))
        {
            let before = &text[..at];
            if !is_blank(before) {
                prior.push(with_text(part, before));
            }
            if let Some((index, text)) = prior.iter().enumerate().find_map(|(i, part)| {
                let text = text_of_part(part)?;
                left_strip(&text)
                    .strip_prefix(PRIOR_CONTEXT)
                    .map(|text| (i, left_strip(text).to_owned()))
            }) {
                if text.is_empty() {
                    prior.remove(index);
                } else {
                    prior[index] = with_text(&prior[index], &text);
                }
            }
            return Some(prior).filter(|prior| !prior.is_empty());
        }
        prior.push(part.clone());
    }
    for (index, part) in parts.iter().enumerate() {
        if let Some(text) = text_of_part(part)
            && let Some(at) = text.find(Wtf8::new(SUMMARY_END))
        {
            let remainder = left_strip(&text[at + SUMMARY_END.len()..]);
            let mut live = Vec::new();
            if !remainder.is_empty() {
                live.push(with_text(part, remainder));
            }
            live.extend_from_slice(&parts[index + 1..]);
            return Some(live).filter(|live| !live.is_empty());
        }
    }
    None
}

pub(super) fn with_text(part: &Json, text: &Wtf8) -> Json {
    if let Some(mut fields) = part.to_object() {
        fields.insert("text", Json::from(text));
        return Json::from(&fields);
    }
    Json::from(text)
}

pub(super) fn left_strip(text: &Wtf8) -> &Wtf8 {
    text.trim_start_matches(|point| point.is_char_and(is_whitespace))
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
