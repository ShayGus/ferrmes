//! The size of saved messages in tokens, as Hermes guesses it from the text of the message in Python. The rules and the
//! numbers are from Hermes (MIT, see `test-kit/HERMES-LICENSE`): `agent/model_metadata.py`,
//! `agent/replayed_reasoning.py` and `persistence/conversation/messages.py`.

use ferrmes_types::{
    Content, Effect, Json, Message, MessageDetails, OtherMessage, PlatformMessageId, ProviderJson,
    Role, StoredMessage, bytes_repr, str_repr,
};
use serde_json::{Value, json};

use crate::tokens::{estimate_tokens_rough, python_repr};

const TOKENS_OF_A_PICTURE: usize = 1500;
const PICTURES: [&str; 2] = ["image_url", "input_image"];
const SOUNDS: [&str; 2] = ["input_audio", "audio"];
const STRIPPED: &str = "[stripped]";

/// Which thoughts of the model count.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Thoughts {
    All,
    /// Those of the last answer. Most model servers get no older ones.
    OfTheLastAnswer,
}

pub(crate) fn tokens_of_messages(messages: &[StoredMessage], thoughts: Thoughts) -> usize {
    let last_answer = messages
        .iter()
        .rposition(|message| is_answer(&message.body));
    let tokens = messages.iter().enumerate().map(|(place, message)| {
        let has_thoughts = thoughts == Thoughts::All || Some(place) == last_answer;
        tokens_of_message(message, has_thoughts)
    });
    tokens.sum()
}

pub(crate) fn is_answer(body: &Message) -> bool {
    match body {
        Message::Assistant(_) => true,
        Message::Other(message) => message.role == Role::Assistant,
        _ => false,
    }
}

fn tokens_of_message(stored: &StoredMessage, has_thoughts: bool) -> usize {
    let body = all_fields(&stored.body);
    let details = &stored.details;
    let is_answer = body.role == Role::Assistant;
    let api = details
        .api_content
        .as_deref()
        .filter(|text| !text.is_empty() && (is_answer || body.role == Role::User));
    let content = api.map_or_else(|| content_repr(&body.content), str_repr);
    let mut fields = Fields(Vec::new());
    fields.set("role", &str_repr(body.role.as_str()));
    fields.set("content", &content);
    // A message from the file always has this mark in Hermes.
    fields.set("_db_persisted", "True");
    if details.compressed_summary {
        fields.set("_compressed_summary", "True");
    }
    if let Some(id) = body.call_id.as_ref().filter(|id| !id.as_wtf8().is_empty()) {
        fields.set("tool_call_id", &str_repr(id.as_wtf8()));
    }
    fields.set_text("tool_name", body.tool_name.as_deref());
    fields.set_text(
        "effect_disposition",
        body.effect.as_ref().map(Effect::as_str),
    );
    if !body.tool_calls.is_empty() {
        let calls = body.tool_calls.iter().map(|call| json_repr(call.as_json()));
        let calls: Vec<String> = calls.collect();
        fields.set("tool_calls", &format!("[{}]", calls.join(", ")));
    }
    let id = details.platform_message_id.as_ref();
    fields.set_text("message_id", id.map(PlatformMessageId::as_str));
    if details.observed {
        fields.set("observed", "True");
    }
    let mut hidden = 0;
    if is_answer {
        fields.set_text("finish_reason", body.finish_reason.as_deref());
        if has_thoughts {
            let content = body.reasoning.content.as_deref();
            // A request has the thoughts only once.
            let text = body.reasoning.text.as_deref();
            let is_twice = content.is_some_and(|content| !content.trim().is_empty());
            fields.set_text("reasoning", text.filter(|_| !is_twice));
            if let Some(content) = content {
                fields.set("reasoning_content", &str_repr(content));
            }
        }
        if let Some(items) = value_of(body.reasoning.codex_reasoning_items.as_ref()) {
            hidden = tokens_of_hidden_thoughts(&items, details);
            fields.set(
                "codex_reasoning_items",
                &python_repr(&without_hidden(items)),
            );
        }
        if let Some(items) = value_of(body.reasoning.codex_message_items.as_ref()) {
            fields.set("codex_message_items", &python_repr(&items));
        }
    }
    estimate_tokens_rough(&fields.repr()) + pictures(&body.content) * TOKENS_OF_A_PICTURE + hidden
}

/// The fields of a message in Python, each with its `repr`. As in Hermes, an empty text is no field.
struct Fields(Vec<String>);

impl Fields {
    fn set(&mut self, name: &str, repr: &str) {
        self.0.push(format!("'{name}': {repr}"));
    }

    fn set_text(&mut self, name: &str, text: Option<&str>) {
        if let Some(text) = text.filter(|text| !text.is_empty()) {
            self.set(name, &str_repr(text));
        }
    }

    fn repr(&self) -> String {
        format!("{{{}}}", self.0.join(", "))
    }
}

fn all_fields(body: &Message) -> OtherMessage {
    match body.clone() {
        Message::Other(message) => *message,
        Message::System(message) => OtherMessage::new(Role::System, message.content),
        Message::User(message) => OtherMessage::new(Role::User, message.content),
        Message::Assistant(message) => OtherMessage {
            tool_calls: message.tool_calls,
            reasoning: message.reasoning,
            finish_reason: message.finish_reason,
            ..OtherMessage::new(Role::Assistant, message.content)
        },
        Message::Tool(message) => OtherMessage {
            call_id: message.call_id,
            tool_name: message.tool_name,
            effect: message.effect,
            ..OtherMessage::new(Role::Tool, message.content)
        },
    }
}

fn content_repr(content: &Content) -> String {
    let json = match content {
        Content::Empty => return "None".to_owned(),
        Content::Text(text) => return str_repr(text.as_str()),
        Content::Bytes(bytes) => return bytes_repr(bytes),
        Content::Json(json) => json,
    };
    match read(json) {
        Some(Value::Array(parts)) => {
            python_repr(&parts.into_iter().map(without_media).collect::<Value>())
        }
        _ => json_repr(json),
    }
}

/// The data of a picture or a sound costs no text.
fn without_media(part: Value) -> Value {
    let kind = part.get("type").and_then(Value::as_str);
    match kind {
        Some(kind) if PICTURES.contains(&kind) => json!({"type": kind, "image": STRIPPED}),
        Some(kind) if SOUNDS.contains(&kind) => json!({"type": kind, "audio": STRIPPED}),
        _ => part,
    }
}

fn pictures(content: &Content) -> usize {
    let Content::Json(json) = content else {
        return 0;
    };
    let parts = read(json);
    let parts = parts.iter().filter_map(Value::as_array).flatten();
    let kinds = parts.filter_map(|part| part.get("type")?.as_str());
    kinds.filter(|kind| PICTURES.contains(kind)).count()
}

/// The price of thoughts that only the model server can read. It counted them when the model had them, and an old file has
/// only their length.
fn tokens_of_hidden_thoughts(items: &Value, details: &MessageDetails) -> usize {
    let by_length = |item: &Value| {
        let hidden = item.get("encrypted_content").and_then(Value::as_str);
        let length = hidden.map_or(0, |hidden| hidden.chars().count());
        let is_of_xai = item.get("_issuer_kind").and_then(Value::as_str) == Some("xai_responses");
        let characters_of_a_token = if is_of_xai { 1.6 } else { 13.5 };
        #[expect(
            clippy::cast_precision_loss,
            clippy::cast_possible_truncation,
            clippy::cast_sign_loss,
            reason = "Python divides and cuts the fraction off in the same way"
        )]
        {
            (length as f64 / characters_of_a_token) as usize
        }
    };
    let items = items.as_array().map_or(&[][..], Vec::as_slice);
    let is_thought = |item: &&Value| {
        item.is_object() && item.get("type").and_then(Value::as_str) != Some("compaction")
    };
    let by_length = items.iter().filter(is_thought).map(by_length).sum();
    if by_length == 0 {
        return 0;
    }
    let counted = details.display_metadata.get("reasoning_tokens");
    let counted = counted
        .and_then(Json::to_i64)
        .and_then(|count| usize::try_from(count).ok());
    counted.filter(|&count| count > 0).unwrap_or(by_length)
}

fn without_hidden(mut items: Value) -> Value {
    for item in items.as_array_mut().into_iter().flatten() {
        if let Some(hidden) = item.get_mut("encrypted_content") {
            *hidden = Value::String(String::new());
        }
    }
    items
}

fn value_of(json: Option<&ProviderJson>) -> Option<Value> {
    let value = match json? {
        ProviderJson::Value(json) => read(json),
        ProviderJson::Text(text) => serde_json::from_str(text).ok(),
    };
    value.filter(|value| !value.is_null())
}

/// `None` for the few values that Python can read and this reader cannot, for example half of a surrogate pair.
fn read(json: &Json) -> Option<Value> {
    serde_json::from_str(json.as_str()).ok()
}

/// `repr` of the value. Its JSON has almost the same length, so it stands for a value that [`read`] does not take.
fn json_repr(json: &Json) -> String {
    read(json).map_or_else(|| json.as_str().to_owned(), |value| python_repr(&value))
}
