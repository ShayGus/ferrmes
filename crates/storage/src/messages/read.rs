//! A message from its row.

use ferrmes_types::{
    Content, Effect, Json, JsonObject, MessageDetails, MessageId, MessageLinks, OtherMessage,
    ProviderJson, Reasoning, StoredMessage, StoredValue, Timestamp, ToolCall, ToolCallId,
};
use rusqlite::types::ValueRef;

use crate::{
    StoreError,
    columns::{Cells, is_truthy},
    hermes_format::{StoredLinks, content_from_text, json, provider_json_from_text},
};

pub(super) fn message(
    mut cells: Cells<'_>,
    warnings: &mut Vec<&'static str>,
) -> Result<StoredMessage, StoreError> {
    let body = OtherMessage {
        role: cells.text("role")?.unwrap_or_default().into(),
        content: content(&cells, warnings)?,
        tool_calls: tool_calls(&mut cells, warnings)?,
        reasoning: Reasoning {
            text: cells.text("reasoning")?,
            content: cells.text("reasoning_content")?,
            details: provider_json(&mut cells, "reasoning_details")?,
            codex_reasoning_items: provider_json(&mut cells, "codex_reasoning_items")?,
            codex_message_items: provider_json(&mut cells, "codex_message_items")?,
        },
        finish_reason: cells.text("finish_reason")?,
        token_count: cells.integer("token_count")?,
        call_id: cells.text("tool_call_id")?.map(ToolCallId::from),
        tool_name: cells.text("tool_name")?,
        effect: cells.text("effect_disposition")?.map(Effect::from),
    };
    Ok(StoredMessage {
        id: MessageId::new(cells.row_id()?),
        body: body.into_role_type(),
        timestamp: timestamp(&mut cells)?,
        uid: cells.id("message_uid")?,
        details: MessageDetails {
            platform_message_id: cells.id("platform_message_id")?,
            observed: cells.flag("observed")?,
            compressed_summary: cells.flag("_compressed_summary")?,
            api_content: cells.text("api_content")?,
            display_kind: cells.text("display_kind")?,
            display_metadata: display_metadata(&mut cells, warnings)?,
        },
        links: MessageLinks {
            absorbed: links(&mut cells, "absorbed_message_uids")?,
            tool_calls: links(&mut cells, "tool_call_uids")?,
            answered_call: cells.id("tool_call_uid")?,
        },
        unusual: cells.into_unusual(),
    })
}

fn content(cells: &Cells<'_>, warnings: &mut Vec<&'static str>) -> Result<Content, StoreError> {
    Ok(match cells.get("content")? {
        ValueRef::Null => Content::Empty,
        ValueRef::Integer(number) => Json::from(number).into(),
        ValueRef::Real(number) => Json::from(number).into(),
        ValueRef::Text(text) => {
            content_from_text(String::from_utf8_lossy(text).into_owned(), warnings)?
        }
        ValueRef::Blob(bytes) => Content::Bytes(bytes.to_vec()),
    })
}

/// The calls, if the cell has a list with some. Hermes gives each other JSON as it is, and an empty list for text that
/// is no JSON.
fn tool_calls(
    cells: &mut Cells<'_>,
    warnings: &mut Vec<&'static str>,
) -> Result<Vec<ToolCall>, StoreError> {
    let column = "tool_calls";
    let cell = cells.get(column)?;
    if !is_truthy(cell) {
        cells.keep_cell(column, cell);
        return Ok(Vec::new());
    }
    let json = json::or_warn(json::from_cell(cell), || {
        warnings.push("Failed to deserialize tool_calls in get_messages, falling back to []")
    })?;
    let json = json.unwrap_or_else(|| Json::from_iter::<[Json; 0]>([]));
    let items = json.to_items().unwrap_or_default();
    if items.is_empty() && !json.is_null() {
        cells.keep(column, StoredValue::Json(json));
    }
    Ok(items.into_iter().map(ToolCall::from).collect())
}

fn provider_json(
    cells: &mut Cells<'_>,
    column: &'static str,
) -> rusqlite::Result<Option<ProviderJson>> {
    Ok(cells.text(column)?.map(provider_json_from_text))
}

fn timestamp(cells: &mut Cells<'_>) -> rusqlite::Result<Option<Timestamp>> {
    let cell = cells.get("timestamp")?;
    if let Ok(seconds) = cell.as_f64_or_null() {
        return Ok(seconds.map(Timestamp::from_secs_f64));
    }
    cells.keep_cell("timestamp", cell);
    Ok(None)
}

/// The ids, if Hermes would write the same text for them: it gives the text of the cell to a reader.
fn links<T: StoredLinks>(cells: &mut Cells<'_>, column: &'static str) -> rusqlite::Result<T> {
    let Some(text) = cells.text(column)? else {
        return Ok(T::default());
    };
    let links = Json::parse(&text).ok().and_then(|json| T::from_json(&json));
    if let Some(links) = links
        && links.to_json().is_some_and(|json| json.as_str() == text)
    {
        return Ok(links);
    }
    cells.keep(column, StoredValue::Text(text));
    Ok(T::default())
}

fn display_metadata(
    cells: &mut Cells<'_>,
    warnings: &mut Vec<&'static str>,
) -> Result<JsonObject, StoreError> {
    const INVALID: &str = "Ignoring invalid display metadata on message row";

    let column = "display_metadata";
    let cell = cells.get(column)?;
    let metadata = match cell {
        ValueRef::Null => return Ok(JsonObject::default()),
        ValueRef::Text(_) => {
            let Some(metadata) = json::or_warn(json::from_cell(cell), || warnings.push(INVALID))?
            else {
                return Ok(JsonObject::default());
            };
            // An older Hermes put the JSON into a JSON text one time too often.
            match metadata.to_text() {
                Some(text) => {
                    match json::or_warn(Json::parse_wtf8(&text), || warnings.push(INVALID))? {
                        Some(metadata) => metadata.to_object(),
                        None => return Ok(JsonObject::default()),
                    }
                }
                None => metadata.to_object(),
            }
        }
        _ => None,
    };
    let Some(metadata) = metadata else {
        warnings.push("Ignoring non-object display metadata on message row");
        return Ok(JsonObject::default());
    };
    if metadata.is_empty() {
        cells.keep(column, StoredValue::Json((&metadata).into()));
    }
    Ok(metadata)
}
