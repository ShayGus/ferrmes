//! Puts a message into its row.

use std::borrow::Cow;

use ferrmes_types::{
    Effect, Json, MessageDetails, MessageId, MessageLinks, MessageUid, PlatformMessageId,
    ProviderJson, Reasoning, SessionId, Timestamp, ToolCall, ToolCallUid,
};
use rusqlite::{Transaction, ffi, named_params};

use super::{Fields, identity::display_identity};
use crate::{
    StoreError,
    hermes_format::{StoredLinks, content_to_cell, json, provider_json_to_text},
};

const INSERT: &str = include_str!("insert.sql");
/// The name in the display metadata for what a message says about the use of data.
const DATA_USE: &str = "data_use";

/// A message, together with all that the store gives to it.
pub(super) struct NewRow<'a> {
    pub(super) session: &'a SessionId,
    pub(super) fields: Fields<'a>,
    pub(super) details: &'a MessageDetails,
    pub(super) data_use: &'a [String],
    pub(super) timestamp: Timestamp,
    pub(super) uid: &'a MessageUid,
    pub(super) links: &'a MessageLinks,
}

impl NewRow<'_> {
    pub(super) fn insert(&self, tx: &Transaction<'_>) -> Result<MessageId, StoreError> {
        let Self {
            fields,
            details,
            links,
            ..
        } = self;
        if fields.role.as_str().is_empty() {
            return Err(StoreError::NoRole);
        }
        let content = content_to_cell(fields.content)?;
        let calls = fields.tool_calls;
        let tool_calls: Option<Json> =
            (!calls.is_empty()).then(|| calls.iter().map(ToolCall::as_json).collect());
        let tool_calls = tool_calls.as_ref().map(Json::as_str);
        let identity = display_identity(*fields, details, &content, tool_calls, self.timestamp);
        let reasoning = |field: fn(&Reasoning) -> Option<&String>| fields.reasoning.and_then(field);
        let provider_json = |field: fn(&Reasoning) -> Option<&ProviderJson>| {
            let json = fields.reasoning.and_then(field);
            json.map_or(Ok(None), provider_json_to_text)
        };
        let call_id = fields.call_id.map(|id| id.as_wtf8().as_str());
        let call_id = call_id.transpose().map_err(|_| StoreError::HalfCharacter)?;
        let id = tx
            .prepare_cached(INSERT)?
            .insert(named_params! {
                ":session_id": self.session.as_str(),
                ":role": fields.role.as_str(),
                ":content": content,
                ":tool_call_id": call_id,
                ":tool_calls": tool_calls,
                ":tool_name": fields.tool_name,
                ":effect_disposition": fields.effect.map(Effect::as_str),
                ":timestamp": self.timestamp.as_secs_f64(),
                ":token_count": fields.token_count,
                ":finish_reason": fields.finish_reason,
                ":reasoning": reasoning(|it| it.text.as_ref()),
                ":reasoning_content": reasoning(|it| it.content.as_ref()),
                ":reasoning_details": provider_json(|it| it.details.as_ref())?,
                ":codex_reasoning_items": provider_json(|it| it.codex_reasoning_items.as_ref())?,
                ":codex_message_items": provider_json(|it| it.codex_message_items.as_ref())?,
                ":platform_message_id": details.platform_message_id.as_ref().map(PlatformMessageId::as_str),
                ":observed": details.observed,
                ":compressed_summary": details.compressed_summary,
                ":api_content": details.api_content,
                ":display_kind": details.display_kind,
                ":display_metadata": self.display_metadata().as_ref().map(Json::as_str),
                ":display_identity": identity,
                ":message_uid": self.uid.as_str(),
                ":absorbed_message_uids": links.absorbed.to_json().as_ref().map(Json::as_str),
                ":tool_call_uids": links.tool_calls.to_json().as_ref().map(Json::as_str),
                ":tool_call_uid": links.answered_call.as_ref().map(ToolCallUid::as_str),
            })
            .map_err(|error| self.insert_error(error))?;
        take_own_place(tx, id)?;
        Ok(MessageId::new(id))
    }

    /// A message needs its chat. This is the only rule of the table that another table can break.
    fn insert_error(&self, error: rusqlite::Error) -> StoreError {
        let code = error.sqlite_error().map(|error| error.extended_code);
        if code.is_some_and(|code| code.get() == ffi::SQLITE_CONSTRAINT_FOREIGNKEY) {
            return StoreError::NoSession(self.session.clone());
        }
        error.into()
    }

    fn display_metadata(&self) -> Option<Json> {
        let mut metadata = Cow::Borrowed(&self.details.display_metadata);
        if !self.data_use.is_empty() {
            let data_use = self.data_use.iter().map(|text| Json::from(text.as_str()));
            metadata.to_mut().insert(DATA_USE, data_use.collect());
        }
        json::object_if_any(&metadata)
    }
}

/// A trigger can give a message the place of another one that looks the same. A new message has its own place.
fn take_own_place(tx: &Transaction<'_>, id: i64) -> rusqlite::Result<()> {
    tx.prepare_cached(
        "UPDATE messages SET display_order = id WHERE id = ? AND display_order != id",
    )?
    .execute([id])?;
    Ok(())
}
