//! The messages of a chat in their form in `state.db`: what a turn saves, and what the gateway reads back.

use std::borrow::Cow;

use ferrmes_storage::{ShownMessage, has_notes};
use ferrmes_tools::{
    LoggedRow,
    replay::{
        ReplayMessage, expire_dangerous_confirmations, note_unanswered_calls,
        sanitize_replay_history,
    },
};
use ferrmes_types::{
    BatchMessage, CallUids, Content, Effect, Json, JsonObject, Message as Body, MessageDetails,
    MessageId, MessageLinks, NewMessage, OtherMessage, PlatformMessageId, ProviderJson, Reasoning,
    Role as StoredRole, StoredMessage, Timestamp, ToolCall, ToolCallId, ToolCallUid,
};
use serde::Serialize;
use serde_json::{Map, Value, json, value::RawValue};
use uuid::Uuid;

use super::{
    ids::{AdmissionId, SessionId, SubmissionId},
    is_python_truthy,
    llm::{AnswerKind, Message, Role},
    message_times::Clock,
    reasoning::{Items, Thoughts},
    session::Inbound,
    text::read_json,
    turn::{Added, Life},
};

/// Where a question comes from.
pub(super) enum Asked<'q> {
    ByClient {
        chat: &'q SessionId,
        admission: &'q AdmissionId,
        submission: &'q SubmissionId,
    },
    InChatApp(&'q Inbound),
}

/// The question of a turn.
pub(super) fn question(
    asked: &Asked<'_>,
    text: &str,
    text_for_model: Option<&str>,
) -> BatchMessage {
    let (id, time, metadata) = match asked {
        Asked::ByClient {
            chat,
            admission,
            submission,
        } => {
            let owner = owner([
                "local".into(),
                Value::Null,
                Value::Null,
                chat.to_string().into(),
                Value::Null,
                admission.to_string().into(),
            ]);
            let metadata = json!({"gateway_input_owner": owner, "submission_id": submission});
            (Some(admission.to_string()), None, metadata)
        }
        Asked::InChatApp(inbound) => {
            let mut metadata = json!({"gateway_input_owner": inbound.owner});
            if let Some(is_expected) = inbound.is_answer_expected {
                metadata["reply_expected"] = is_expected.into();
            }
            (inbound.id.clone(), Some(inbound.sent_at), metadata)
        }
    };
    let details = MessageDetails {
        platform_message_id: id.and_then(|id| PlatformMessageId::new(id).ok()),
        api_content: text_for_model
            .filter(|for_model| *for_model != text)
            .map(str::to_owned)
            .or_else(|| again(text)),
        display_metadata: to_object(metadata),
        ..MessageDetails::default()
    };
    let mut question = new_message(OtherMessage::new(StoredRole::User, text), details);
    question.message.timestamp = time;
    question
}

/// Leaves a question without content.
pub(super) fn take_text(question: &mut BatchMessage) {
    question.message.body = OtherMessage::new(StoredRole::User, Content::Empty).into_role_type();
}

/// The text for the model in the next turns, if a read of the message gives another one back.
fn again(text: &str) -> Option<String> {
    has_notes(text).then(|| text.to_owned())
}

/// The name of a message in all chats of all apps, as in Hermes: from the platform, the profile, the scope, the chat, the
/// thread and the id of the message.
pub(super) fn owner(place: [Value; 6]) -> String {
    let place = Json::from(Value::from_iter(place));
    Uuid::new_v5(&Uuid::NAMESPACE_URL, place.as_str().as_bytes()).to_string()
}

/// A message that the tools put into the chat, as the model gets it. `None` for a message that it does not get.
pub(super) fn of_tools(row: LoggedRow) -> Option<Added> {
    let NewMessage { body, details, .. } = &row.row.message;
    let mut message = message_for_model(body, details)?;
    message.text_is_last = row.is_of_wrong_call;
    Some(Added::logged(message, row))
}

/// A message that a turn added after its question.
pub(super) fn answer(added: &Added) -> BatchMessage {
    if let Some(logged) = &added.logged {
        return logged.row.clone();
    }
    let role = StoredRole::from(added.message.role.as_str().to_owned());
    let thoughts = added.message.thoughts.as_deref();
    let body = OtherMessage {
        reasoning: thoughts.map_or_default(reasoning),
        finish_reason: added.finish_reason.as_deref().map(str::to_owned),
        ..OtherMessage::new(role, &*added.message.content)
    };
    let details = MessageDetails {
        api_content: added
            .for_model
            .as_deref()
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

/// Hermes puts the tools, the model and the platform into this note, but its table keeps only the role.
pub(super) fn first_note() -> NewMessage {
    let body = OtherMessage::new(StoredRole::from("session_meta"), Content::Empty);
    new_message(body, MessageDetails::default()).message
}

/// Whether the model still has to answer after this message. A note is no part of the talk.
pub(super) fn waits(message: &Body) -> Option<bool> {
    let role = match message {
        Body::User(_) | Body::Tool(_) => return Some(true),
        Body::Assistant(_) => return Some(false),
        Body::System(_) => return None,
        Body::Other(message) => &message.role,
    };
    match role {
        StoredRole::User | StoredRole::Tool => Some(true),
        StoredRole::Assistant => Some(false),
        _ => None,
    }
}

/// The thoughts as the file has them.
pub(super) fn reasoning(thoughts: &Thoughts) -> Reasoning {
    let details = Some(&thoughts.details).filter(|details| !details.is_empty());
    Reasoning {
        text: thoughts.text.clone(),
        content: thoughts.content.clone(),
        details: details.map(|details| ProviderJson::Value(Value::from(details.clone()).into())),
        ..Reasoning::default()
    }
}

/// The thoughts in a row of the file.
fn thoughts_in(saved: &Reasoning) -> Thoughts {
    let value = |name: &str, json: &Option<ProviderJson>| of_provider(name, json.as_ref());
    let details = value("reasoning_details", &saved.details);
    let items = value("codex_reasoning_items", &saved.codex_reasoning_items);
    let messages = value("codex_message_items", &saved.codex_message_items);
    Thoughts {
        text: saved.text.clone().filter(|text| !text.is_empty()),
        content: saved.content.clone(),
        details: match details {
            Some(Value::Array(details)) => details,
            _ => Vec::new(),
        },
        items: Items::new(items.as_ref(), messages.as_ref()),
    }
}

/// What a row of the file has from a provider. The log line is from Hermes (MIT, see test-kit/HERMES-LICENSE).
fn of_provider(name: &str, saved: Option<&ProviderJson>) -> Option<Value> {
    let value = match saved? {
        ProviderJson::Text(text) if text.is_empty() => return None,
        ProviderJson::Text(text) => Json::parse(text).map_or_else(
            |_| {
                tracing::warn!(target: "hermes_state", "Failed to deserialize {name}, falling back to None");
                Value::Null
            },
            |json| to_value(&json),
        ),
        ProviderJson::Value(json) => to_value(json),
    };
    Some(value).filter(|value| !value.is_null())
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

/// Marks the task that Hermes wrote again after a summary of older messages.
const RESTATED_TASK: &str = "compaction_inflight_task_restatement";

/// The chat before a question.
#[derive(Default)]
pub(super) struct Past {
    /// What the model gets of it.
    pub(super) messages: Vec<Message>,
    pub(super) last_row: i64,
    pub(super) unanswered: Option<LastResult>,
    /// What the bot overheard in a group, if it does not stand in the messages.
    pub(super) overheard: Option<String>,
}

/// The last message is the result of a tool, so the turn before the question stopped without an answer.
#[derive(Clone, Copy)]
pub(super) struct LastResult {
    pub(super) time: Option<Timestamp>,
}

impl Past {
    /// `now` is the time of the question. With `separates_overheard`, a message that the bot only overheard is no question
    /// of the past (`_build_gateway_agent_history` in `gateway/run.py` of Hermes).
    pub(super) fn new(
        mut chat: Vec<StoredMessage>,
        now: Timestamp,
        separates_overheard: bool,
        clock: Option<&Clock>,
    ) -> Self {
        if let Some(clock) = clock {
            for stored in &mut chat {
                stamp(stored, clock);
            }
        }
        let last_row = chat.last().and_then(|last| last.id.sqlite_id());
        let last = chat.iter().rfind(|stored| is_for_model(&stored.body));
        let time = last.and_then(|last| last.timestamp);
        let is_overheard = |stored: &StoredMessage| {
            separates_overheard
                && stored.details.observed
                && matches!(&stored.body, Body::User(message) if !text_of(&message.content).is_empty())
        };
        let (overheard, mut chat): (Vec<_>, Vec<_>) = chat.into_iter().partition(is_overheard);
        let overheard = overheard.iter().filter_map(|stored| match &stored.body {
            Body::User(message) => Some(text_of(&message.content).trim().to_owned()),
            _ => None,
        });
        let overheard = overheard.collect::<Vec<_>>().join("\n").trim().to_owned();
        chat.retain(|stored| is_for_model(&stored.body));
        let messages = for_model(chat, now, message_for_model);
        let ends_with_result = messages.last().is_some_and(|last| last.role == Role::Tool);
        Self {
            messages,
            last_row: last_row.map_or(0, MessageId::get),
            unanswered: ends_with_result.then_some(LastResult { time }),
            overheard: Some(overheard).filter(|text| !text.is_empty()),
        }
    }

    /// The chat that a program of the API server sent with its question. Each message counts, also an empty one and one
    /// of another role (`_load_turn_history` in `gateway/run_turn_runner.py` of Hermes). `saved` is the chat in the
    /// file.
    pub(super) fn of_a_program(
        chat: Vec<StoredMessage>,
        saved: &[StoredMessage],
        now: Timestamp,
    ) -> Self {
        let ends_with_result = matches!(chat.last().map(|last| &last.body), Some(Body::Tool(_)));
        let last = saved.iter().rfind(|stored| is_for_model(&stored.body));
        let time = last.and_then(|last| last.timestamp);
        Self {
            messages: for_model(chat, now, message_of_a_program),
            unanswered: ends_with_result.then_some(LastResult { time }),
            ..Self::default()
        }
    }
}

/// Puts the time before a message of a person. A text of the gateway about older messages has none, as its first send.
fn stamp(stored: &mut StoredMessage, clock: &Clock) {
    let details = &mut stored.details;
    let is_restated = details.display_metadata.get(RESTATED_TASK);
    let is_restated = is_restated.is_some_and(|value| is_python_truthy(&to_value(value)));
    if details.compressed_summary || is_restated {
        return;
    }
    if let Body::User(message) = &mut stored.body
        && let Content::Text(text) = &mut message.content
        && !text.is_empty()
    {
        let api = details.api_content.as_deref();
        let stamped = clock.stamp_saved(text, api, stored.timestamp);
        *text = stamped.text;
        details.api_content = stamped.api;
    }
}

/// The messages that the model gets of the chat with a question from `now`.
///
/// Hermes: `canonicalize_replay_history` in `agent/replay_cleanup.py`, and the first pass of `repair_message_sequence` in
/// `session_rules/turns.py`.
fn for_model(
    messages: Vec<StoredMessage>,
    now: Timestamp,
    shown: impl Fn(&Body, &MessageDetails) -> Option<Message>,
) -> Vec<Message> {
    let messages = messages.into_iter().map(ReplayMessage::from);
    let messages = sanitize_replay_history(messages.collect());
    let (messages, _) = note_unanswered_calls(expire_dangerous_confirmations(messages, now));
    let messages = messages.iter();
    let messages = messages.filter_map(|message| shown(&message.body, &message.details));
    messages.collect()
}

/// A message in the chat that a program sent.
fn message_of_a_program(body: &Body, details: &MessageDetails) -> Option<Message> {
    let (role, content) = match body {
        Body::User(message) => (Role::User, &message.content),
        Body::System(message) => (Role::System, &message.content),
        Body::Other(message) => {
            let role = match message.role.as_str() {
                "developer" => Role::Developer,
                "function" => Role::Function,
                _ => Role::Unknown,
            };
            (role, &message.content)
        }
        Body::Assistant(_) | Body::Tool(_) => return message_for_model(body, details),
    };
    // As in Hermes, the model reads the same text of a person again.
    let for_model = details.api_content.as_deref();
    let for_model = for_model.filter(|text| role == Role::User && !text.is_empty());
    let text = for_model.map_or_else(|| text_of(content).into(), Cow::Borrowed);
    Some(Message::new(role, &text))
}

/// Hermes keeps notes about the chat under a role of their own.
fn is_for_model(body: &Body) -> bool {
    !matches!(body, Body::System(_) | Body::Other(_))
}

/// A message without its details. `None` for a message that the model does not get.
fn message_for_model(body: &Body, details: &MessageDetails) -> Option<Message> {
    let (role, content, of_tools) = match body {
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
        Body::System(_) | Body::Other(_) => return None,
    };
    let (thoughts, reason) = match body {
        Body::Assistant(message) => (
            Some(thoughts_in(&message.reasoning)),
            message.finish_reason.as_deref(),
        ),
        _ => (None, None),
    };
    let items = thoughts
        .as_ref()
        .map_or(Items::None, |thoughts| thoughts.items);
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
        kind: AnswerKind::of(reason, items),
        thoughts: thoughts
            .filter(|thoughts| *thoughts != Thoughts::default())
            .map(Into::into),
        ..Message::new(role, &shown)
    })
}

/// The text of a content. A list of parts comes as its JSON.
pub(super) fn text_of(content: &Content) -> String {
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
    fields.set_links(&stored.links);
    fields.set_metadata(&details.display_metadata);
    let time = stored.timestamp.map(Timestamp::as_secs_f64);
    fields.set_some(
        "timestamp",
        time.filter(|time| *time != 0.0).map(Value::from),
    );
    fields.set_answered_call(
        body.call_id.as_ref(),
        body.tool_name.as_deref(),
        body.effect.as_ref(),
    );
    fields.set_calls(&body.tool_calls);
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
        for (name, saved) in [
            ("reasoning_details", &reasoning.details),
            ("codex_reasoning_items", &reasoning.codex_reasoning_items),
            ("codex_message_items", &reasoning.codex_message_items),
        ] {
            fields.set_some(name, of_provider(name, saved.as_ref()));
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

/// The messages of a turn in its result, with their rows if they are saved, or with the time `now`.
pub(super) fn in_result(added: &[Added], now: Timestamp) -> Vec<Value> {
    let added = added.iter().map(|added| {
        let mut fields = Fields::default();
        let BatchMessage {
            message: NewMessage { body, details, .. },
            ..
        } = &answer(added);
        fields.set("role", json!(added.message.role));
        match body {
            Body::Assistant(message) => {
                fields.set("content", text_of(&message.content));
                fields.set_calls(&message.tool_calls);
                fields.set_text("finish_reason", message.finish_reason.as_deref());
                // Hermes says of each answer of the model whether it has thoughts, but not of a text of its own.
                if !message.tool_calls.is_empty() || added.message.thoughts.is_some() {
                    fields.set_thoughts(added, &message.reasoning);
                }
            }
            Body::Tool(message) => {
                fields.set("content", text_of(&message.content));
                let effect = message.effect.as_ref();
                let name = message.tool_name.as_deref();
                // Hermes writes this field only for a tool that ran.
                let of_tool = name.filter(|_| !added.message.text_is_last);
                fields.set_answered_call(message.call_id.as_ref(), of_tool, effect);
                fields.set_text("name", name);
            }
            _ => fields.set("content", &*added.message.content),
        }
        let is_said_again = details.api_content.as_deref() == Some(&*added.message.content);
        let for_model = details.api_content.as_deref();
        fields.set_text("api_content", for_model.filter(|_| !is_said_again));
        fields.set_text("display_kind", details.display_kind.as_deref());
        fields.set_metadata(&details.display_metadata);
        if added.life == Life::PartOfCut {
            let mark = match added.message.role {
                Role::Assistant => "_length_continuation_fragment",
                _ => "_length_continuation_nudge",
            };
            fields.set(mark, true);
        }
        fields.set_text("_merged_turn_prefix", added.before_addition.as_deref());
        let row = added.saved();
        if let Some(row) = row {
            fields.set("_db_persisted", true);
            fields.set("_row_id", row.id.get());
            fields.set_text("_db_row_snapshot", row.snapshot.as_deref());
            fields.set_links(&row.links);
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

pub(super) fn to_value(json: &Json) -> Value {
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

    fn set_calls(&mut self, calls: &[ToolCall]) {
        if !calls.is_empty() {
            let calls = calls.iter().map(|call| to_value(call.as_json()));
            self.set("tool_calls", Value::from_iter(calls));
        }
    }

    /// The live message of Hermes has `reasoning` also for an answer of the model without thoughts.
    fn set_thoughts(&mut self, added: &Added, thoughts: &Reasoning) {
        self.set("reasoning", thoughts.text.clone());
        self.set_some(
            "reasoning_content",
            thoughts.content.clone().map(Value::from),
        );
        let details = of_provider("reasoning_details", thoughts.details.as_ref());
        self.set_some("reasoning_details", details);
        let signature = added
            .message
            .thoughts
            .as_deref()
            .and_then(Thoughts::signature);
        self.set_some("extra_content", signature.cloned());
    }

    fn set_answered_call(
        &mut self,
        call: Option<&ToolCallId>,
        tool: Option<&str>,
        effect: Option<&Effect>,
    ) {
        let id = call.map(|id| to_value(&Json::from(id.as_wtf8())));
        self.set_some("tool_call_id", id);
        self.set_text("tool_name", tool);
        self.set_text("effect_disposition", effect.map(Effect::as_str));
    }

    fn set_links(&mut self, links: &MessageLinks) {
        let uid = |uid: &ToolCallUid| to_value(&Json::from(uid.as_wtf8()));
        let calls = links.tool_calls.iter().map(|(id, uids)| {
            let uids = match uids {
                CallUids::One(one) => uid(one),
                CallUids::Each(uids) => uids.iter().map(uid).collect(),
            };
            (id.as_wtf8().to_string_lossy().into_owned(), uids)
        });
        let calls: Map<_, _> = calls.collect();
        self.set_some("_tool_call_uids", (!calls.is_empty()).then(|| calls.into()));
        let answered = links.answered_call.as_ref();
        self.set_some("_tool_call_uid", answered.map(uid));
    }

    fn set_metadata(&mut self, metadata: &JsonObject) {
        let metadata = (!metadata.is_empty()).then(|| to_value(&metadata.into()));
        self.set_some("display_metadata", metadata);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use ferrmes_types::{StoredMessageId, UserMessage};
    use std::collections::{BTreeMap, HashMap};

    #[test]
    fn a_legacy_chat_keeps_its_exact_row_number_on_the_wire()
    -> Result<(), Box<dyn std::error::Error>> {
        const ID: &str = "18446744073709551617";
        let message = ShownMessage {
            is_archived: false,
            message: StoredMessage {
                id: StoredMessageId::from_decimal(ID).ok_or("legacy row ID was rejected")?,
                body: UserMessage::new("Read the report").into(),
                timestamp: Some(Timestamp::from_secs_f64(1.5)),
                uid: None,
                details: MessageDetails::default(),
                links: MessageLinks::default(),
                unusual: BTreeMap::new(),
            },
        };
        let reply = serde_json::to_string(&shown(&message)?)?;
        let fields: HashMap<String, Box<RawValue>> = serde_json::from_str(&reply)?;
        assert_eq!(fields["row_id"].get(), ID);
        Ok(())
    }
}
