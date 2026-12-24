//! The content of a message. It is a text, or a list of parts such as texts and pictures.

use base16ct::lower;
use serde_json::{Map, Value, json};
use sha2::{Digest, Sha256};

use super::{
    media::{image, sound},
    reply::{WrongContent, refused},
};
use crate::gateway::{
    profiles::http::ask,
    python::{is_true, json_dumps, repr, str_of, strip, write_json_line},
    rules::{
        Answer, Call, HermesError, Rule,
        values::{Bytes, Object, Plain, Tuple, members},
    },
};

/// The most signs of a text.
/// `gateway.platforms.api_server:_cap_text` of Hermes.
const LONGEST: usize = 65_536;
/// The most parts of a list.
/// `gateway.platforms.api_server:_cap_list` of Hermes.
const MOST_PARTS: usize = 1_000;
const MOST_LEVELS: u32 = 10;

pub(in crate::gateway::profiles) const RULES: &[Rule] = &[
    Rule::plain(
        "gateway.platforms.api_server:_normalize_chat_content",
        &[],
        |call| {
            let Plain(content) = call.get("content")?;
            let (level, most) = (call.get("_depth")?, call.get("_max_depth")?);
            Some(as_text(&content, level, most).into())
        },
    ),
    Rule::plain(
        "gateway.platforms.api_server:_normalize_multimodal_content",
        &[],
        |call| {
            let Plain(content) = call.get("content")?;
            let content = checked(&content, call.get("allow_audio")?);
            Some(Answer::result(content.map(Plain).map_err(Into::into)))
        },
    ),
    Rule::plain(
        "gateway.platforms.api_server:_content_has_visible_payload",
        &[],
        |call| Some(is_visible(&call.get::<Plain>("content")?.0).into()),
    ),
    Rule::plain(
        "gateway.platforms.api_server:_session_chat_user_message",
        &[],
        |call| {
            let Plain(body) = call.get("body")?;
            let param: String = call.get("param")?;
            let items = match message(&body, &param) {
                Ok(content) => (Plain(content).into(), Value::Null),
                Err(refusal) => (Value::Null, refusal),
            };
            Answer::of(&Tuple { items })
        },
    ),
    Rule::flow(
        "gateway.platforms.api_server:_request_turn_author",
        &[],
        |call| {
            Box::pin(async move {
                let Plain(body) = call.get("body")?;
                Some(Answer::result(author(&call, &body).await))
            })
        },
    ),
    Rule::plain(
        "gateway.platforms.api_server:_chat_usage_payload",
        &[],
        |call| {
            let Plain(usage) = call.get("usage")?;
            Some(chat_tokens(&usage).into())
        },
    ),
    Rule::plain(
        "gateway.platforms.api_server:_responses_usage_payload",
        &[],
        |call| Some(answer_tokens(&call.get::<Plain>("usage")?.0).into()),
    ),
    Rule::plain(
        "gateway.platforms.api_server:_make_request_fingerprint",
        &[],
        |call| {
            let Plain(body) = call.get("body")?;
            let names: Value = call.get("keys")?;
            let names = members(&names)?.iter().map(Value::as_str);
            let names: Vec<_> = names.collect::<Option<_>>()?;
            Some(fingerprint(&body, &names).into())
        },
    ),
    Rule::flow(
        "gateway.platforms.api_server:_derive_chat_session_id",
        &[],
        |call| {
            Box::pin(async move {
                let system: Option<String> = call.get("system_prompt")?;
                let system = system.unwrap_or_default();
                let Plain(first) = call.get("first_user_message")?;
                let profile: Option<String> = call.get("profile")?;
                let id = session_of(&call, &system, &first, profile).await;
                Some(Answer::result(id))
            })
        },
    ),
    Rule::plain("gateway.platforms.api_server:_sse_frame", &[], |call| {
        let Plain(data) = call.get("data")?;
        let id: Option<i64> = call.get("id")?;
        let event: Option<String> = call.get("event")?;
        let id = id.map_or_default(|id| format!("id: {id}\n"));
        let event = event.filter(|event| !event.is_empty());
        let event = event.map_or_default(|event| format!("event: {event}\n"));
        let mut frame = format!("{id}{event}data: ").into_bytes();
        if call.get("ensure_ascii")? {
            frame.extend(json_dumps(&data).ok()?.into_bytes());
        } else {
            write_json_line(&mut frame, &data).ok()?;
        }
        frame.extend(b"\n\n");
        Answer::of(&Bytes(frame))
    }),
    Rule::flow(
        "gateway.platforms.api_server:_auto_truncate_response_history",
        &[],
        |call| {
            Box::pin(async move {
                let limit: i64 = call.get("limit")?;
                let messages: Vec<Value> = call.get("conversation_history")?;
                let limit = usize::try_from(limit).unwrap_or_default();
                if limit == 0 || messages.len() <= limit {
                    return Some(Object::argument("conversation_history").into());
                }
                let is_summary = "gateway.platforms.api_server:_is_compressed_summary_message";
                let mut summaries = Vec::new();
                for message in &messages {
                    match ask(&call, is_summary, json!([message])).await {
                        Ok(is_summary) => summaries.push(is_summary),
                        Err(error) => return Some(Answer::raises(error)),
                    }
                }
                Some(newest(messages, &summaries, limit).into())
            })
        },
    ),
];

/// The check sum of some fields of a request. The same request has the same sum.
pub(super) fn fingerprint(body: &Value, names: &[&str]) -> String {
    let field = |name: &&str| {
        let value = body.get(*name).cloned().unwrap_or_default();
        ((*name).to_owned(), value)
    };
    let part: Map<_, _> = names.iter().map(field).collect();
    lower::encode_string(&Sha256::digest(repr(&part.into())))
}

/// The id of a chat that has no name. Each request of it has the same first message.
pub(super) async fn session_of(
    call: &Call,
    system: &str,
    first: &Value,
    profile: Option<String>,
) -> Result<String, HermesError> {
    let mut seed = format!("{system}\n{}", str_of(first));
    // Two profiles must not share a chat because it begins with the same text.
    if let Some(profile) = profile.filter(|name| !name.is_empty() && name != "default") {
        let is_own = "gateway.platforms.api_server:_names_launch_profile";
        if !ask::<bool>(call, is_own, json!([profile])).await? {
            seed = format!("{profile}\0{seed}");
        }
    }
    let sum = lower::encode_string(&Sha256::digest(seed));
    Ok(format!("api-{}", &sum[..16]))
}

const TOKENS: [&str; 3] = ["input_tokens", "output_tokens", "total_tokens"];

/// The tokens of a turn, with the names of a chat.
pub(super) fn chat_tokens(usage: &Value) -> Value {
    let names = ["prompt_tokens", "completion_tokens", "total_tokens"];
    tokens(usage, names)
}

/// The tokens of a turn, with the names of the Responses API.
pub(super) fn answer_tokens(usage: &Value) -> Value {
    tokens(usage, TOKENS)
}

/// The counts of the agent with other names.
fn tokens(usage: &Value, names: [&str; 3]) -> Value {
    let counts = TOKENS.map(|name| usage.get(name).cloned().unwrap_or_else(|| 0.into()));
    names
        .into_iter()
        .map(str::to_owned)
        .zip(counts)
        .collect::<Map<_, _>>()
        .into()
}

/// The first signs of a long text.
fn short(text: &str) -> &str {
    let end = text.char_indices().nth(LONGEST);
    end.map_or(text, |(end, _)| &text[..end])
}

/// The kind of a part of the content.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Kind {
    Text,
    Image,
    Sound,
    File,
    Other,
}

impl Kind {
    fn of(part: &Value) -> Self {
        let kind = part.get("type").filter(|kind| is_true(kind)).map(str_of);
        match strip(&kind.unwrap_or_default().to_lowercase()) {
            "text" | "input_text" | "output_text" => Self::Text,
            "image_url" | "input_image" => Self::Image,
            "input_audio" => Self::Sound,
            "file" | "input_file" => Self::File,
            _ => Self::Other,
        }
    }
}

/// All texts of a content in one, for a message that can have only text.
pub(super) fn flat(content: &Value) -> String {
    as_text(content, 0, MOST_LEVELS)
}

/// All texts of a content in one. It leaves out each part that is no text.
fn as_text(content: &Value, level: u32, most_levels: u32) -> String {
    let parts = match content {
        Value::Null => return String::new(),
        _ if level > most_levels => return String::new(),
        Value::Array(parts) => parts,
        other => return short(&str_of(other)).to_owned(),
    };
    let (mut texts, mut length) = (Vec::new(), 0);
    for part in parts.iter().take(MOST_PARTS) {
        let text = match part {
            Value::String(text) => text.clone(),
            Value::Object(_) if Kind::of(part) == Kind::Text => {
                let text = part.get("text").filter(|text| is_true(text));
                text.map_or_default(str_of)
            }
            Value::Array(_) => as_text(part, level + 1, most_levels),
            _ => String::new(),
        };
        if !text.is_empty() {
            let text = short(&text).to_owned();
            length += text.chars().count();
            texts.push(text);
        }
        if length >= LONGEST {
            break;
        }
    }
    short(&texts.join("\n")).to_owned()
}

/// The content in the form that the agent knows: a text, or a list if there is more than text in it.
pub(super) fn checked(content: &Value, with_sound: bool) -> Result<Value, WrongContent> {
    let parts = match content {
        Value::Array(parts) => parts,
        other => return Ok(flat(other).into()),
    };
    let as_part = |text: &str| json!({"type": "text", "text": short(text)});
    let mut result = Vec::new();
    for part in parts.iter().take(MOST_PARTS) {
        let fields = match part {
            Value::String(text) => {
                if !text.is_empty() {
                    result.push(as_part(text));
                }
                continue;
            }
            Value::Object(fields) => fields,
            _ => continue,
        };
        match Kind::of(part) {
            Kind::Text => {
                let text = fields.get("text").filter(|text| !text.is_null());
                let text = text.map_or_default(str_of);
                if !text.is_empty() {
                    result.push(as_part(&text));
                }
            }
            Kind::Image => result.push(image(fields)?),
            Kind::Sound if with_sound => result.push(sound(fields)?),
            Kind::File => {
                let message = "Inline image inputs are supported, but uploaded files and document inputs are not \
                               supported on this endpoint.";
                return Err(WrongContent::new("unsupported_content_type", message));
            }
            Kind::Sound | Kind::Other => {
                let kind = repr(fields.get("type").unwrap_or_default());
                let message = format!(
                    "Unsupported content part type {kind}. Only text and image_url/input_image parts are supported."
                );
                return Err(WrongContent::new("unsupported_content_type", &message));
            }
        }
    }
    let text = |part: &Value| Some(part.get("text")?.as_str()?.to_owned());
    match result.iter().map(text).collect::<Option<Vec<_>>>() {
        Some(texts) => Ok(texts.join("\n").into()),
        None => Ok(result.into()),
    }
}

/// Whether there is something to answer: a text, a picture or a sound.
pub(super) fn is_visible(content: &Value) -> bool {
    let has_text = |text: &Value| !strip(&str_of(text)).is_empty();
    match content {
        Value::String(text) => !strip(text).is_empty(),
        Value::Array(parts) => parts.iter().any(|part| match Kind::of(part) {
            Kind::Image | Kind::Sound => true,
            Kind::Text => part
                .get("text")
                .is_some_and(|text| is_true(text) && has_text(text)),
            Kind::File | Kind::Other => false,
        }),
        _ => false,
    }
}

/// Who writes, if another bot sends the message.
pub(super) async fn author(call: &Call, body: &Value) -> Result<Value, HermesError> {
    match body.get("author") {
        None | Some(Value::Null) => Ok(Value::Null),
        Some(author @ Value::Object(_)) => {
            let read = "agent.turn_author:parse_turn_author";
            ask(call, read, json!([Plain(author.clone())])).await
        }
        Some(_) => {
            let text = "author must be an object";
            Err(HermesError::new("builtins:ValueError", text))
        }
    }
}

/// The message of a request to a chat. The error is the answer to the client.
pub(super) fn message(body: &Value, param: &str) -> Result<Value, Value> {
    let get = |name| body.get(name).filter(|value| is_true(value));
    let content = get("message")
        .or_else(|| body.get("input"))
        .unwrap_or_default();
    if !is_visible(content) {
        let code = json!({"code": "missing_message"});
        return Err(refused(400, "Missing 'message' field", code));
    }
    checked(content, false).map_err(|error| error.answer(param))
}

/// The newest messages of a long chat. A summary of older messages always stays.
fn newest(messages: Vec<Value>, summaries: &[bool], limit: usize) -> Vec<Value> {
    let kept = summaries.iter().filter(|is_summary| **is_summary).count();
    let (mut summaries_left, others) = (kept.min(limit), limit.saturating_sub(kept));
    let mut others_before = (messages.len() - kept).saturating_sub(others);
    let mut result = Vec::with_capacity(limit);
    for (message, is_summary) in messages.into_iter().zip(summaries) {
        let is_kept = if *is_summary {
            let is_kept = summaries_left > 0;
            summaries_left = summaries_left.saturating_sub(1);
            is_kept
        } else {
            let is_kept = others_before == 0;
            others_before = others_before.saturating_sub(1);
            is_kept
        };
        if is_kept {
            result.push(message);
        }
    }
    result
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_content_with_only_texts_is_a_text() {
        let content =
            json!(["a", {"type": "INPUT_TEXT", "text": "b"}, 5, {"type": "text", "text": ""}]);
        assert_eq!(checked(&content, false), Ok("a\nb".into()));
        assert_eq!(as_text(&content, 0, MOST_LEVELS), "a\nb");
        let content = json!([{"type": "text", "text": "a"}, {"type": "input_image", "image_url": "https://a/b"}]);
        let picture = json!({"type": "image_url", "image_url": {"url": "https://a/b"}});
        assert_eq!(
            checked(&content, false),
            Ok(json!([{"type": "text", "text": "a"}, picture]))
        );
        assert!(checked(&json!([{"type": "file"}]), true).is_err());
        assert!(checked(&json!([{"type": "input_audio"}]), false).is_err());
    }

    #[test]
    fn a_summary_stays_in_a_short_chat() {
        let chat = || (0..6).map(Value::from).collect::<Vec<_>>();
        let summaries = |place: &[usize]| (0..6).map(|i| place.contains(&i)).collect::<Vec<_>>();
        assert_eq!(newest(chat(), &summaries(&[]), 2), [4, 5]);
        assert_eq!(newest(chat(), &summaries(&[1]), 3), [1, 4, 5]);
        assert_eq!(newest(chat(), &summaries(&[0, 1, 2]), 2), [0, 1]);
    }
}
