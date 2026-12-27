//! The messages of a chat in their form in `state.db`: what a turn saves, and what the gateway reads back.

use ferrmes_storage::{Appended, ShownMessage, has_notes};
use ferrmes_types::{
    BatchMessage, Content, Effect, Json, JsonObject, Message as Body, MessageDetails, MessageLinks,
    NewMessage, OtherMessage, PlatformMessageId, ProviderJson, Role as StoredRole, StoredMessage,
    Timestamp,
};
use serde::Serialize;
use serde_json::{Map, Value, json, value::RawValue};
use uuid::Uuid;

use super::{
    ids::{AdmissionId, SessionId, SubmissionId},
    llm::{Message, Role},
    text::read_json,
    turn::Added,
};

/// The question of a turn.
pub(super) fn question(
    chat: &SessionId,
    admission: &AdmissionId,
    submission: &SubmissionId,
    text: &str,
    text_for_model: Option<&str>,
) -> BatchMessage {
    let metadata = json!({
        "gateway_input_owner": owner(chat, admission), "submission_id": submission,
    });
    let details = MessageDetails {
        platform_message_id: PlatformMessageId::new(admission.to_string()).ok(),
        api_content: text_for_model
            .filter(|for_model| *for_model != text)
            .map(str::to_owned)
            .or_else(|| again(text)),
        display_metadata: to_object(metadata),
        ..MessageDetails::default()
    };
    new_message(OtherMessage::new(StoredRole::User, text), details)
}

/// The text for the model in the next turns, if a read of the message gives another one back.
fn again(text: &str) -> Option<String> {
    has_notes(text).then(|| text.to_owned())
}

/// The name of the message in all chats of all apps, as in Hermes.
fn owner(chat: &SessionId, admission: &AdmissionId) -> String {
    let place = [
        Value::from("local"),
        Value::Null,
        Value::Null,
        chat.to_string().into(),
        Value::Null,
        admission.to_string().into(),
    ];
    let place = Json::from(Value::from_iter(place));
    Uuid::new_v5(&Uuid::NAMESPACE_URL, place.as_str().as_bytes()).to_string()
}

/// A message that a turn added after its question.
pub(super) fn answer(added: &Added) -> BatchMessage {
    let role = match added.message.role {
        Role::User => StoredRole::User,
        Role::Assistant => StoredRole::Assistant,
        Role::Tool => StoredRole::Tool,
    };
    let body = OtherMessage {
        finish_reason: added.finish_reason.map(str::to_owned),
        ..OtherMessage::new(role, &*added.message.content)
    };
    let details = MessageDetails {
        api_content: added
            .for_model
            .map(str::to_owned)
            .or_else(|| again(&added.message.content)),
        display_kind: added.display_kind.map(str::to_owned),
        display_metadata: added
            .display_metadata
            .clone()
            .map_or_else(JsonObject::default, to_object),
        ..MessageDetails::default()
    };
    new_message(body, details)
}

fn new_message(body: OtherMessage, details: MessageDetails) -> BatchMessage {
    BatchMessage {
        message: NewMessage {
            body: body.into_role_type(),
            timestamp: None,
            uid: None,
            details,
        },
        links: MessageLinks::default(),
        data_use: Vec::new(),
        replay: ferrmes_types::BatchReplay::Fresh,
    }
}

fn to_object(value: Value) -> JsonObject {
    Json::from(value).to_object().unwrap_or_default()
}

/// The messages that the model gets of the chat with the next question.
pub(super) fn for_model(messages: &[StoredMessage]) -> Vec<Message> {
    messages.iter().filter_map(message_for_model).collect()
}

/// A message without its details. `None` for a message that the model does not get.
fn message_for_model(stored: &StoredMessage) -> Option<Message> {
    let details = &stored.details;
    let (role, content, of_tools) = match &stored.body {
        Body::User(message) => (Role::User, &message.content, Map::new()),
        Body::Assistant(message) => {
            let calls = message.tool_calls.iter();
            let calls: Value = calls.map(|call| to_value(call.as_json())).collect();
            let has_calls = !message.tool_calls.is_empty();
            let calls = has_calls.then(|| ("tool_calls".to_owned(), calls));
            (
                Role::Assistant,
                &message.content,
                calls.into_iter().collect(),
            )
        }
        Body::Tool(message) => {
            let id = message.call_id.as_ref();
            let id = id.map(|id| to_value(&Json::from(id.as_wtf8())));
            let fields = Map::from_iter([("tool_call_id".to_owned(), id.into())]);
            (Role::Tool, &message.content, fields)
        }
        // Hermes keeps notes about the chat under a role of their own.
        Body::System(_) | Body::Other(_) => return None,
    };
    let stored = text_of(content);
    let api = details
        .api_content
        .as_deref()
        .map(str::trim)
        .filter(|text| !text.is_empty());
    let shown = api.map_or_else(|| stored.trim().to_owned(), str::to_owned);
    // Some model servers refuse an empty message. A question that stands alone still keeps `api`.
    if role == Role::User && shown.is_empty() {
        return None;
    }
    Some(Message {
        is_null: *content == Content::Empty && !of_tools.is_empty(),
        of_tools,
        is_summary: details.compressed_summary,
        stored: stored.into(),
        ..Message::new(role, &shown)
    })
}

/// The text of a content. A list of parts comes as its JSON.
fn text_of(content: &Content) -> String {
    match content {
        Content::Empty => String::new(),
        Content::Text(text) => text.clone(),
        Content::Json(json) => json.to_string(),
        Content::Bytes(bytes) => String::from_utf8_lossy(bytes).into_owned(),
    }
}

/// The message for a client.
#[derive(Serialize)]
pub(super) struct ShownRow {
    #[serde(flatten)]
    fields: Map<String, Value>,
    row_id: Box<RawValue>,
}

pub(super) fn shown(shown: &ShownMessage) -> serde_json::Result<ShownRow> {
    let stored = &shown.message;
    let details = &stored.details;
    let mut fields = Fields::default();
    let body = match stored.body.clone() {
        Body::Other(message) => *message,
        Body::System(message) => OtherMessage::new(StoredRole::System, message.content),
        Body::User(message) => OtherMessage::new(StoredRole::User, message.content),
        Body::Assistant(message) => OtherMessage {
            tool_calls: message.tool_calls,
            reasoning: message.reasoning,
            finish_reason: message.finish_reason,
            ..OtherMessage::new(StoredRole::Assistant, message.content)
        },
        Body::Tool(message) => OtherMessage {
            call_id: message.call_id,
            tool_name: message.tool_name,
            effect: message.effect,
            ..OtherMessage::new(StoredRole::Tool, message.content)
        },
    };
    let is_assistant = body.role == StoredRole::Assistant;
    fields.set("role", body.role.as_str());
    fields.set(
        "content",
        match &body.content {
            Content::Empty => Value::Null,
            Content::Json(json) => to_value(json),
            content => text_of(content).into(),
        },
    );
    fields.set("_db_persisted", true);
    let uid = stored.uid.as_ref();
    fields.set_some(
        "message_uid",
        uid.map(|uid| to_value(&Json::from(uid.as_wtf8()))),
    );
    fields.set_text("api_content", details.api_content.as_deref());
    fields.set_text("display_kind", details.display_kind.as_deref());
    let metadata = &details.display_metadata;
    let metadata = (!metadata.is_empty()).then(|| to_value(&metadata.into()));
    fields.set_some("display_metadata", metadata);
    let time = stored.timestamp.map(Timestamp::as_secs_f64);
    fields.set_some(
        "timestamp",
        time.filter(|time| *time != 0.0).map(Value::from),
    );
    let call_id = body.call_id.as_ref();
    fields.set_some(
        "tool_call_id",
        call_id.map(|id| to_value(&Json::from(id.as_wtf8()))),
    );
    fields.set_text("tool_name", body.tool_name.as_deref());
    fields.set_text(
        "effect_disposition",
        body.effect.as_ref().map(Effect::as_str),
    );
    if !body.tool_calls.is_empty() {
        let calls = body.tool_calls.iter().map(|call| to_value(call.as_json()));
        fields.set("tool_calls", Value::from_iter(calls));
    }
    let message_id = details.platform_message_id.as_ref();
    fields.set_text("message_id", message_id.map(PlatformMessageId::as_str));
    if details.observed {
        fields.set("observed", true);
    }
    if is_assistant {
        let reasoning = &body.reasoning;
        fields.set_text("finish_reason", body.finish_reason.as_deref());
        fields.set_text("reasoning", reasoning.text.as_deref());
        fields.set_some(
            "reasoning_content",
            reasoning.content.clone().map(Value::from),
        );
        for (name, json) in [
            ("reasoning_details", &reasoning.details),
            ("codex_reasoning_items", &reasoning.codex_reasoning_items),
            ("codex_message_items", &reasoning.codex_message_items),
        ] {
            let value = json.as_ref().and_then(|json| match json {
                ProviderJson::Text(text) if text.is_empty() => None,
                ProviderJson::Text(text) => Json::parse(text).map_or_else(
                    |_| {
                        tracing::warn!(target: "hermes_state", "Failed to deserialize {name}, falling back to None");
                        None
                    },
                    |json| Some(to_value(&json)),
                ),
                ProviderJson::Value(json) => Some(to_value(json)),
            });
            fields.set_some(name, value.filter(|value| !value.is_null()));
        }
    }
    if shown.is_archived {
        fields.set("archived", true);
    }
    // Legacy IDs can exceed the integer range of serde_json::Value.
    Ok(ShownRow {
        fields: fields.0,
        row_id: RawValue::from_string(stored.id.to_string())?,
    })
}

/// The messages of a turn in its result, with their `rows` if they are saved, or with the time `now`.
pub(super) fn in_result(added: &[Added], rows: &[Appended], now: Timestamp) -> Vec<Value> {
    let mut rows = rows.iter();
    let added = added.iter().map(|added| {
        let mut fields = Fields::default();
        fields.set("role", json!(added.message.role));
        fields.set("content", &*added.message.content);
        fields.set_text("finish_reason", added.finish_reason);
        fields.set_text("api_content", added.for_model);
        fields.set_text("display_kind", added.display_kind);
        fields.set_some("display_metadata", added.display_metadata.clone());
        if added.is_of_a_cut {
            let mark = match added.message.role {
                Role::Assistant => "_length_continuation_fragment",
                Role::User | Role::Tool => "_length_continuation_nudge",
            };
            fields.set(mark, true);
        }
        fields.set_text("_merged_turn_prefix", added.before_addition.as_deref());
        let row = rows.next();
        if let Some(row) = row {
            fields.set("_db_persisted", true);
            fields.set("_row_id", row.id.get());
            if let Some(uid) = &row.uid {
                fields.set("message_uid", to_value(&Json::from(uid.as_wtf8())));
            }
        }
        let time = row.map_or(now, |row| row.timestamp);
        fields.set("timestamp", time.as_secs_f64());
        fields.0.into()
    });
    added.collect()
}

fn to_value(json: &Json) -> Value {
    read_json(json.as_str())
}

/// The fields of a message for a client. As in Hermes, an empty text is no value.
#[derive(Default)]
struct Fields(Map<String, Value>);

impl Fields {
    fn set(&mut self, name: &str, value: impl Into<Value>) {
        self.0.insert(name.to_owned(), value.into());
    }

    fn set_some(&mut self, name: &str, value: Option<Value>) {
        if let Some(value) = value {
            self.set(name, value);
        }
    }

    fn set_text(&mut self, name: &str, text: Option<&str>) {
        self.set_some(name, text.filter(|text| !text.is_empty()).map(Value::from));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use ferrmes_types::{StoredMessageId, UserMessage};

    #[test]
    #[expect(
        clippy::unwrap_used,
        reason = "the recorded legacy row must serialize as an exact decimal"
    )]
    fn a_legacy_chat_keeps_its_exact_row_number_on_the_wire() {
        const ID: &str = "18446744073709551617";
        let message = ShownMessage {
            is_archived: false,
            message: StoredMessage {
                id: StoredMessageId::from_decimal(ID).unwrap(),
                body: UserMessage::new("Read the report").into(),
                timestamp: Some(Timestamp::from_secs_f64(1.5)),
                uid: None,
                details: MessageDetails::default(),
                links: MessageLinks::default(),
                unusual: Default::default(),
            },
        };
        let reply = serde_json::to_string(&shown(&message).unwrap()).unwrap();
        let fields: std::collections::HashMap<String, Box<RawValue>> =
            serde_json::from_str(&reply).unwrap();
        assert_eq!(fields["row_id"].get(), ID);
    }
}
