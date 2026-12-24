//! A message from its row.

use ferrmes_types::{
    Content, Effect, MessageDetails, MessageId, MessageLinks, OtherMessage, ProviderJson,
    Reasoning, StoredMessage, ToolCallId,
};
use rusqlite::Row;
use serde_json::{Map, Value};
use tracing::{warn, warn_span};

use crate::{
    columns,
    hermes_format::{content_from_text, json},
};

pub(super) fn message(row: &Row<'_>) -> rusqlite::Result<StoredMessage> {
    let id = row.get("id")?;
    let _span = warn_span!("message", id).entered();
    let body = OtherMessage {
        role: columns::value::<String>(row, "role")?
            .unwrap_or_default()
            .into(),
        content: columns::value(row, "content")?.map_or(Content::Empty, content_from_text),
        tool_calls: columns::json(row, "tool_calls")?,
        reasoning: Reasoning {
            text: columns::value(row, "reasoning")?,
            content: columns::value(row, "reasoning_content")?,
            details: provider_json(row, "reasoning_details")?,
            codex_reasoning_items: provider_json(row, "codex_reasoning_items")?,
            codex_message_items: provider_json(row, "codex_message_items")?,
        },
        finish_reason: columns::value(row, "finish_reason")?,
        token_count: columns::value(row, "token_count")?,
        call_id: columns::value::<String>(row, "tool_call_id")?.map(ToolCallId::from),
        tool_name: columns::value(row, "tool_name")?,
        effect: columns::value::<String>(row, "effect_disposition")?.map(Effect::from),
    };
    Ok(StoredMessage {
        id: MessageId::new(id),
        body: body.into_role_type(),
        timestamp: columns::timestamp(row, "timestamp")?,
        uid: columns::id(row, "message_uid")?,
        details: MessageDetails {
            platform_message_id: columns::id(row, "platform_message_id")?,
            observed: columns::value(row, "observed")?.unwrap_or_default(),
            compressed_summary: columns::value(row, "_compressed_summary")?.unwrap_or_default(),
            api_content: columns::value(row, "api_content")?,
            display_kind: columns::value(row, "display_kind")?,
            display_metadata: columns::value(row, "display_metadata")?
                .map_or_else(Map::new, display_metadata),
        },
        links: MessageLinks {
            absorbed: columns::json(row, "absorbed_message_uids")?,
            tool_calls: columns::json(row, "tool_call_uids")?,
            answered_call: columns::id(row, "tool_call_uid")?,
        },
    })
}

fn provider_json(row: &Row<'_>, column: &str) -> rusqlite::Result<Option<ProviderJson>> {
    Ok(columns::value::<String>(row, column)?.map(|text| {
        json::from_str(&text).map_or_else(|_| ProviderJson::Text(text), ProviderJson::Value)
    }))
}

/// An older Hermes put the JSON into a JSON text one time too often.
fn display_metadata(text: String) -> Map<String, Value> {
    let mut metadata = Value::String(text);
    for _ in 0..2 {
        if let Value::String(text) = &metadata {
            metadata = json::from_str(text).unwrap_or_default();
        }
    }
    if let Value::Object(metadata) = metadata {
        return metadata;
    }
    warn!("the stored display metadata is damaged, so it is not used");
    Map::new()
}
