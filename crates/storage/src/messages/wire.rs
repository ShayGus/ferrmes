//! The messages of a chat as Hermes puts them into a request.
//!
//! Hermes: `as_openai_message` in `persistence/conversation/messages.py` (MIT, see `test-kit/HERMES-LICENSE`).

use ferrmes_types::{
    Effect, Json, JsonObject, MessageId, MessageUid, ProviderJson, Role, SessionId, StoredMessage,
    ToolCall, ToolCallId,
};
use rusqlite::OptionalExtension as _;

use super::fields::Fields;
use crate::{Reader, StoreError, hermes_format::StoredLinks as _};

impl Reader {
    /// The messages that the model gets, in the form that a request has. Each one says which row it comes from.
    ///
    /// # Errors
    ///
    /// Those of [`Store::messages`](crate::Store::messages).
    pub fn messages_for_a_request(
        &self,
        session: &SessionId,
    ) -> Result<Vec<JsonObject>, StoreError> {
        let messages = self.active_messages(session)?.unwrap_or_default();
        Ok(messages.iter().map(for_a_request).collect())
    }

    /// The row of a message that the model still gets.
    ///
    /// # Errors
    ///
    /// If the file does not work.
    pub fn row_of(
        &self,
        session: &SessionId,
        message: &MessageUid,
    ) -> Result<Option<MessageId>, StoreError> {
        self.read(|conn| {
            let row = conn
                .prepare_cached(
                    "SELECT id FROM messages WHERE session_id = ? AND message_uid = ? AND active = 1
                     ORDER BY id DESC LIMIT 1",
                )?
                .query_row(
                    (session.as_str(), &*message.as_wtf8().to_string_lossy()),
                    |row| row.get(0),
                )
                .optional()?;
            Ok(row.map(MessageId::new))
        })
    }
}

/// A text that Python calls true.
fn filled(text: Option<&str>) -> Option<Json> {
    text.filter(|text| !text.is_empty()).map(Json::from)
}

fn provider(json: Option<&ProviderJson>) -> Option<Json> {
    Some(match json? {
        ProviderJson::Value(json) => json.clone(),
        // The cell has JSON as its text. Another text stays one.
        ProviderJson::Text(text) => Json::parse(text).unwrap_or_else(|_| text.as_str().into()),
    })
}

fn for_a_request(message: &StoredMessage) -> JsonObject {
    let (body, details) = (Fields::from(&message.body), &message.details);
    let metadata = &details.display_metadata;
    let data_use = metadata
        .get("data_use")
        .filter(|uses| uses.to_items().is_some_and(|uses| !uses.is_empty()));
    let calls = body.tool_calls.iter().map(ToolCall::as_json).collect();
    let call_id = body.call_id.map(ToolCallId::as_wtf8);
    let answered = message.links.answered_call.as_ref();
    let mut fields = vec![
        (
            "message_uid",
            message.uid.as_ref().map(|uid| uid.as_wtf8().into()),
        ),
        ("_tool_call_uids", message.links.tool_calls.to_json()),
        ("_tool_call_uid", answered.map(|uid| uid.as_wtf8().into())),
        ("_absorbed_message_uids", message.links.absorbed.to_json()),
        ("api_content", filled(details.api_content.as_deref())),
        ("display_kind", filled(details.display_kind.as_deref())),
        (
            "display_metadata",
            (!metadata.is_empty()).then(|| metadata.into()),
        ),
        ("data_use", data_use.cloned()),
        (
            "timestamp",
            message.timestamp.map(|time| time.as_secs_f64().into()),
        ),
        (
            "tool_call_id",
            call_id.filter(|id| !id.is_empty()).map(Json::from),
        ),
        ("tool_name", filled(body.tool_name)),
        (
            "effect_disposition",
            filled(body.effect.map(Effect::as_str)),
        ),
        ("tool_calls", (!body.tool_calls.is_empty()).then_some(calls)),
        (
            "message_id",
            details
                .platform_message_id
                .as_ref()
                .map(|id| id.as_str().into()),
        ),
        ("observed", details.observed.then(|| true.into())),
    ];
    if *body.role == Role::Assistant
        && let Some(reasoning) = body.reasoning
    {
        fields.extend([
            ("finish_reason", filled(body.finish_reason)),
            ("reasoning", filled(reasoning.text.as_deref())),
            (
                "reasoning_content",
                reasoning.content.as_deref().map(Json::from),
            ),
            ("reasoning_details", provider(reasoning.details.as_ref())),
            (
                "codex_reasoning_items",
                provider(reasoning.codex_reasoning_items.as_ref()),
            ),
            (
                "codex_message_items",
                provider(reasoning.codex_message_items.as_ref()),
            ),
        ]);
    }
    let content = body.content.clone().into_json();
    let mut said = JsonObject::default();
    said.insert("role", body.role.as_str().into());
    said.insert(
        "content",
        content.unwrap_or_else(|| serde_json::Value::Null.into()),
    );
    said.insert("_db_persisted", true.into());
    for (name, value) in fields {
        if let Some(value) = value {
            said.insert(name, value);
        }
    }
    said
}
