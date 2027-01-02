//! What the requests of the API server have in common: the body, the text of a message, and who wrote it.

use axum::http::StatusCode;
use base64::{
    Engine as _, alphabet,
    engine::{GeneralPurpose, GeneralPurposeConfig},
};
use ferrmes_channels::{ApiCall, python_text};
use ferrmes_tools::json_fmt::{json_loads, python_repr};
use ferrmes_types::{
    Content, Effect, Json, JsonObject, MessageDetails, MessageId, MessageLinks, MessageUid,
    OtherMessage, PlatformMessageId, ProviderJson, Reasoning, Role, StoredMessage, Timestamp,
    ToolCall, ToolCallId,
};
use serde_json::{Map, Value, json};
use unicode_general_category::{GeneralCategory, get_general_category};

use super::{
    Api, LONGEST_NAME,
    reply::{Kind, Refused, first_characters, invalid_request},
};
use crate::gateway::{is_python_truthy, text::strip};

/// The longest text of one message (`MAX_NORMALIZED_TEXT_LENGTH`).
const LONGEST_TEXT: usize = 65_536;
/// The most parts of one message (`MAX_CONTENT_LIST_SIZE`).
const MOST_PARTS: usize = 1000;
/// How deep a list of parts can go into other lists.
const DEEPEST_PART: usize = 10;

/// `value.get(name)`, where an absent value is null.
pub(super) fn field<'v>(body: &'v Map<String, Value>, name: &str) -> &'v Value {
    body.get(name).unwrap_or(&Value::Null)
}

/// `_coerce_request_bool`: some programs write `"false"`.
pub(super) fn is_on(value: &Value, default: bool) -> bool {
    match value {
        Value::Bool(value) => *value,
        Value::Number(_) => is_python_truthy(value),
        Value::String(text) => match &*strip(text).to_lowercase() {
            "1" | "true" | "yes" | "on" => true,
            "0" | "false" | "no" | "off" => false,
            _ => default,
        },
        _ => default,
    }
}

/// `_clean_request_string`
pub(super) fn filled(value: &Value) -> Option<String> {
    let text = strip(value.as_str()?);
    (!text.is_empty()).then(|| text.to_owned())
}

/// `value or ""` as a text.
fn text_or_empty(value: Option<&Value>) -> String {
    value
        .filter(|value| is_python_truthy(value))
        .map_or_else(String::new, python_text)
}

/// The type of a part, in small letters.
fn type_of(part: &Map<String, Value>) -> String {
    strip(&text_or_empty(part.get("type"))).to_lowercase()
}

fn is_text(kind: &str) -> bool {
    matches!(kind, "text" | "input_text" | "output_text")
}

fn is_picture(kind: &str) -> bool {
    matches!(kind, "image_url" | "input_image")
}

const SOUND: &str = "input_audio";

/// Reads the body. `None`: it is too large, cannot be read or is no JSON.
pub(super) async fn read_body(call: &mut ApiCall) -> Option<Value> {
    json_loads(&call.text().await.ok()?).ok()
}

/// The text of a message, without the parts that are no text (`_normalize_chat_content`).
pub(super) fn plain_text(content: &Value) -> String {
    plain_text_at(content, 0)
}

fn plain_text_at(content: &Value, depth: usize) -> String {
    if depth > DEEPEST_PART {
        return String::new();
    }
    let items = match content {
        Value::Null => return String::new(),
        Value::String(text) => return first_characters(text, LONGEST_TEXT).to_owned(),
        Value::Array(items) => items,
        other => return first_characters(&python_text(other), LONGEST_TEXT).to_owned(),
    };
    let mut parts = Vec::new();
    let mut length = 0;
    for item in items.iter().take(MOST_PARTS) {
        let part = match item {
            Value::String(text) => text.clone(),
            Value::Object(part) if is_text(&type_of(part)) => text_or_empty(part.get("text")),
            Value::Array(_) => plain_text_at(item, depth + 1),
            _ => String::new(),
        };
        let part = first_characters(&part, LONGEST_TEXT);
        if !part.is_empty() {
            length += part.chars().count();
            parts.push(part.to_owned());
        }
        if length >= LONGEST_TEXT {
            break;
        }
    }
    first_characters(&parts.join("\n"), LONGEST_TEXT).to_owned()
}

/// A part of a message that the agent cannot take.
#[derive(Debug)]
pub(super) struct WrongPart {
    code: &'static str,
    message: String,
}

impl WrongPart {
    fn new(code: &'static str, message: &str) -> Self {
        Self {
            code,
            message: message.to_owned(),
        }
    }

    fn unsupported(message: &str) -> Self {
        Self::new("unsupported_content_type", message)
    }

    fn invalid(message: &str) -> Self {
        Self::new("invalid_content_part", message)
    }
}

/// Checks the content of a message. Only text stays a text. With `allows_sound`, it can be a list of parts
/// (`_normalize_multimodal_content`).
pub(super) fn normalized(content: &Value, allows_sound: bool) -> Result<Value, WrongPart> {
    let items = match content {
        Value::Array(items) => items,
        other => return Ok(plain_text(other).into()),
    };
    let mut parts: Vec<Value> = Vec::new();
    let mut has_picture = false;
    let text_part =
        |text: &str| json!({"type": "text", "text": first_characters(text, LONGEST_TEXT)});
    for item in items.iter().take(MOST_PARTS) {
        let part = match item {
            Value::String(text) if !text.is_empty() => {
                parts.push(text_part(text));
                continue;
            }
            Value::Object(part) => part,
            // A part that is no message, such as a number. Hermes passes over it too.
            _ => continue,
        };
        let kind = type_of(part);
        if is_text(&kind) {
            if let Some(text) = part.get("text").filter(|text| !text.is_null()) {
                let text = python_text(text);
                if !text.is_empty() {
                    parts.push(text_part(&text));
                }
            }
        } else if is_picture(&kind) {
            check_picture(part)?;
            has_picture = true;
        } else if kind == SOUND && allows_sound {
            parts.push(sound(part)?);
        } else if matches!(&*kind, "file" | "input_file") {
            return Err(WrongPart::unsupported(
                "Inline image inputs are supported, but uploaded files and document inputs are not supported on this \
                 endpoint.",
            ));
        } else {
            let kind = python_repr(part.get("type").unwrap_or(&Value::Null));
            return Err(WrongPart::unsupported(&format!(
                "Unsupported content part type {kind}. Only text and image_url/input_image parts are supported."
            )));
        }
    }
    if has_picture {
        return Err(no_pictures());
    }
    if parts.iter().all(|part| part["type"] == "text") {
        let texts = parts.iter().filter_map(|part| part["text"].as_str());
        return Ok(texts.collect::<Vec<_>>().join("\n").into());
    }
    Ok(parts.into())
}

/// The agent of ferrmes cannot give a picture to the model yet.
fn no_pictures() -> WrongPart {
    WrongPart::unsupported(
        "ferrmes cannot give pictures to the model yet. Only text parts are supported.",
    )
}

/// The same for a message that goes to the agent as it is.
pub(super) fn refuse_pictures(content: &Value) -> Result<(), WrongPart> {
    let mut parts = content.as_array().into_iter().flatten();
    let has_picture = |part: &Value| {
        part.as_object()
            .is_some_and(|part| is_picture(&type_of(part)))
    };
    if parts.any(has_picture) {
        Err(no_pictures())
    } else {
        Ok(())
    }
}

/// `normalize_image_part`
fn check_picture(part: &Map<String, Value>) -> Result<(), WrongPart> {
    let picture = part.get("image_url").unwrap_or(&Value::Null);
    let outer = part.get("detail").unwrap_or(&Value::Null);
    let (address, detail) = match picture {
        Value::Object(fields) => (
            fields.get("url").unwrap_or(&Value::Null),
            fields.get("detail").unwrap_or(outer),
        ),
        address => (address, outer),
    };
    let address = filled(address).ok_or_else(|| {
        WrongPart::new(
            "invalid_image_url",
            "Image parts must include a non-empty image URL.",
        )
    })?;
    let address = address.to_lowercase();
    if address.starts_with("data:") {
        if !address.starts_with("data:image/") || !address.contains(',') {
            return Err(WrongPart::unsupported(
                "Only image data URLs are supported. Non-image data payloads are not supported.",
            ));
        }
    } else if !address.starts_with("http://") && !address.starts_with("https://") {
        return Err(WrongPart::new(
            "invalid_image_url",
            "Image inputs must use http(s) URLs or data:image/... URLs.",
        ));
    }
    if !detail.is_null() && filled(detail).is_none() {
        return Err(WrongPart::invalid(
            "Image detail must be a non-empty string when provided.",
        ));
    }
    Ok(())
}

/// `normalize_audio_part`
fn sound(part: &Map<String, Value>) -> Result<Value, WrongPart> {
    if part.get("file_id").is_some_and(is_python_truthy) {
        return Err(WrongPart::unsupported(
            "Audio file_id references are not supported; send the clip inline.",
        ));
    }
    let (sound, address) = (part.get(SOUND), part.get("audio_url"));
    let address = address.and_then(Value::as_str).map(strip);
    let address = address.filter(|address| address.to_lowercase().starts_with("data:"));
    let (data, format) = if let Some(Value::Object(sound)) = sound {
        let format = strip(&text_or_empty(sound.get("format"))).to_lowercase();
        let format = match &*format {
            "wav" => Some("wav"),
            "mp3" => Some("mp3"),
            _ => None,
        };
        (sound.get("data").and_then(Value::as_str), format)
    } else if let Some(address) = address {
        let (header, data) = address.split_once(',').unwrap_or((address, ""));
        let header = header.to_lowercase();
        let kind = header["data:".len()..]
            .split(';')
            .next()
            .unwrap_or_default();
        let format = match strip(kind) {
            "audio/wav" | "audio/x-wav" | "audio/wave" => Some("wav"),
            "audio/mpeg" | "audio/mp3" => Some("mp3"),
            _ => None,
        };
        (Some(data), format.filter(|_| header.contains(";base64")))
    } else {
        return Err(WrongPart::invalid(
            "Audio parts must carry input_audio {data, format} or a base64 audio_url data URL.",
        ));
    };
    let format = format.ok_or_else(|| WrongPart::unsupported("Audio must be wav or mp3."))?;
    let data = data.map(strip).filter(|data| !data.is_empty());
    let data =
        data.ok_or_else(|| WrongPart::invalid("Audio parts must include non-empty base64 data."))?;
    let python = GeneralPurpose::new(
        &alphabet::STANDARD,
        GeneralPurposeConfig::new().with_decode_allow_trailing_bits(true),
    );
    if python.decode(data).is_err() {
        return Err(WrongPart::invalid("Audio data must be valid base64."));
    }
    Ok(json!({"type": SOUND, "input_audio": {"data": data, "format": format}}))
}

/// Whether one of the messages has a sound (`messages_carry_audio`).
pub(super) fn has_sound(messages: &[Value]) -> bool {
    let parts = messages
        .iter()
        .filter_map(|message| message["content"].as_array());
    parts.flatten().any(|part| part["type"] == SOUND)
}

/// Whether a person would see something of the message (`_content_has_visible_payload`).
pub(super) fn is_visible(content: &Value) -> bool {
    match content {
        Value::String(text) => !strip(text).is_empty(),
        Value::Array(parts) => parts.iter().filter_map(Value::as_object).any(|part| {
            let kind = type_of(part);
            is_picture(&kind)
                || kind == SOUND
                || (is_text(&kind) && !strip(&text_or_empty(part.get("text"))).is_empty())
        }),
        _ => false,
    }
}

/// The text of a message that waited in the queue, or why the turn of Hermes fails with it before it begins. Only the
/// input of a run can have wrong parts.
///
/// Hermes: `_execute_claimed` in `gateway/session_ingress.py`.
pub(super) fn text_of_question(content: &Value) -> Result<String, &'static str> {
    let parts = match content {
        Value::String(text) => return Ok(text.clone()),
        Value::Array(parts) => parts,
        other => return Ok(python_text(other)),
    };
    let mut texts = Vec::new();
    for part in parts {
        let part = part
            .as_object()
            .ok_or("AttributeError: a part has no attribute 'get'")?;
        if part.get("type").is_some_and(|kind| kind == "text") {
            let text = part.get("text").ok_or("KeyError: 'text'")?;
            texts.push(text.as_str().ok_or("TypeError: expected str instance")?);
        }
    }
    Ok(texts.join("\n"))
}

/// `_clean_text` of `agent/turn_author.py`.
fn clean_name(value: &Value) -> Option<String> {
    /// The most characters of an id or a name.
    const LONGEST: usize = 200;
    let text: String = value
        .as_str()?
        .chars()
        .filter(|character| {
            !matches!(
                get_general_category(*character),
                GeneralCategory::Control
                    | GeneralCategory::Surrogate
                    | GeneralCategory::Unassigned
                    | GeneralCategory::PrivateUse
            )
        })
        .collect();
    let text = strip(&text);
    (!text.is_empty()).then(|| first_characters(text, LONGEST).to_owned())
}

/// Who wrote the message (`parse_turn_author`). `None`: nobody with an id or a name.
pub(super) fn parse_author(author: &Map<String, Value>) -> Option<Value> {
    let get = |name: &str| field(author, name);
    let (mut id, name) = (clean_name(get("id")), clean_name(get("name")));
    if id.is_none() && name.is_none() {
        return None;
    }
    let is_bot = match get("is_bot") {
        Value::String(text) => matches!(&*strip(text).to_lowercase(), "true" | "1" | "yes"),
        flag @ Value::Bool(_) => is_python_truthy(flag),
        Value::Number(number) => number.as_i64().is_some_and(|number| number != 0),
        _ => false,
    };
    if let Some(origin) = clean_name(get("origin"))
        && let Some(profile) = id.as_deref().and_then(|id| id.strip_prefix("bot:"))
        && !profile.contains('/')
    {
        id = clean_name(&format!("bot:{origin}/{profile}").into());
    }
    let mut parsed = json!({"id": id, "name": name, "is_bot": is_bot});
    if let Some(hops) = get("hops")
        .as_i64()
        .filter(|hops| (1..=1000).contains(hops))
    {
        parsed["hops"] = hops.into();
    }
    Some(parsed)
}

/// The messages that a request has as the chat before its question. None of them knows its row in `state.db`.
pub(super) fn stored_messages(messages: &[Value]) -> Vec<StoredMessage> {
    let messages = messages.iter().filter_map(Value::as_object);
    messages.map(stored_message).collect()
}

fn stored_message(fields: &Map<String, Value>) -> StoredMessage {
    let get = |name: &str| fields.get(name).filter(|value| !value.is_null());
    let text = |name: &str| get(name).map(python_text);
    let items = |name: &str| {
        get(name).map(|value| match value {
            Value::String(text) => ProviderJson::Text(text.clone()),
            value => ProviderJson::Value(Json::from(value.clone())),
        })
    };
    let content = match get("content") {
        None => Content::Empty,
        Some(Value::String(text)) => text.clone().into(),
        Some(other) => other.clone().into(),
    };
    let mut body = OtherMessage::new(Role::from(text("role").unwrap_or_default()), content);
    if let Some(Value::Array(calls)) = get("tool_calls") {
        body.tool_calls = calls.iter().cloned().map(ToolCall::from).collect();
    }
    body.reasoning = Reasoning {
        text: text("reasoning"),
        content: text("reasoning_content"),
        details: items("reasoning_details"),
        codex_reasoning_items: items("codex_reasoning_items"),
        codex_message_items: items("codex_message_items"),
    };
    body.finish_reason = text("finish_reason");
    body.call_id = text("tool_call_id").map(ToolCallId::from);
    body.tool_name = text("tool_name").or_else(|| text("name"));
    body.effect = text("effect_disposition").map(Effect::from);
    let is_marked = |name: &str| get(name).is_some_and(is_python_truthy);
    StoredMessage {
        id: MessageId::new(0).into(),
        body: body.into_role_type(),
        timestamp: get("timestamp")
            .and_then(Value::as_f64)
            .map(Timestamp::from_secs_f64),
        uid: text("message_uid").and_then(|uid| MessageUid::new(uid).ok()),
        details: MessageDetails {
            platform_message_id: text("message_id").and_then(|id| PlatformMessageId::new(id).ok()),
            observed: is_marked("observed"),
            compressed_summary: is_marked("_compressed_summary"),
            api_content: text("api_content"),
            display_kind: text("display_kind"),
            display_metadata: match get("display_metadata") {
                Some(Value::Object(metadata)) => JsonObject::from(metadata.clone()),
                _ => JsonObject::default(),
            },
        },
        links: MessageLinks::default(),
        unusual: std::collections::BTreeMap::default(),
    }
}

/// Whether a name has a character that could end a header.
pub(super) fn breaks_a_header(name: &str) -> bool {
    name.contains(['\r', '\n', '\0'])
}

impl Api {
    /// `_multimodal_validation_error`
    pub(super) fn wrong_part(&self, problem: &WrongPart, param: &str) -> Refused {
        let kind = Kind {
            param: Some(param),
            ..Kind::code(problem.code)
        };
        self.refuse(StatusCode::BAD_REQUEST, &problem.message, kind)
    }

    /// The name that the caller gives to its conversation, in the header `X-Hermes-Session-Key`. The front door checked
    /// the key of the caller (`_parse_session_key_header`).
    pub(super) fn conversation_key(call: &ApiCall) -> Result<Option<String>, Refused> {
        let name = call.header("x-hermes-session-key");
        let name = strip(&name);
        if breaks_a_header(name) {
            return Err(invalid_request("Invalid session key"));
        }
        if name.chars().count() > LONGEST_NAME {
            return Err(invalid_request("Session key too long"));
        }
        Ok((!name.is_empty()).then(|| name.to_owned()))
    }

    /// A body that has to be an object (`_read_json_body`).
    pub(super) async fn read_object(
        &self,
        call: &mut ApiCall,
    ) -> Result<Map<String, Value>, Refused> {
        match read_body(call).await {
            None => Err(self.bad_request("Invalid JSON in request body", "")),
            Some(Value::Object(body)) => Ok(body),
            Some(_) => Err(self.bad_request("Request body must be a JSON object", "")),
        }
    }

    /// Who wrote the message, as the request says it (`_request_turn_author`).
    pub(super) fn author_of(&self, body: &Map<String, Value>) -> Result<Option<Value>, Refused> {
        match field(body, "author") {
            Value::Null => Ok(None),
            Value::Object(author) => Ok(parse_author(author)),
            _ => Err(self.bad_request("author must be an object", "invalid_author")),
        }
    }
}
