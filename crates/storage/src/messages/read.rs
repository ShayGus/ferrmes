//! A message from its row.

use ferrmes_types::{
    Content, Effect, Json, JsonError, JsonObject, MessageDetails, MessageLinks, OtherMessage,
    ProviderJson, Reasoning, StoredMessage, StoredValue, Timestamp, ToolCall, ToolCallId,
};
use rusqlite::types::ValueRef;

use crate::{
    StoreError,
    columns::{Cells, is_truthy},
    hermes_format::{StoredLinks, content_from_text, json},
};

pub(super) fn message(
    cells: Cells<'_>,
    warnings: &mut Vec<&'static str>,
) -> Result<StoredMessage, StoreError> {
    decoded_message(cells, warnings)?
}

pub(super) fn decoded_message(
    cells: Cells<'_>,
    warnings: &mut Vec<&'static str>,
) -> Result<Result<StoredMessage, StoreError>, StoreError> {
    decode(cells, warnings, false)
}

pub(super) fn repaired_message(
    cells: Cells<'_>,
    warnings: &mut Vec<&'static str>,
) -> Result<StoredMessage, StoreError> {
    decode(cells, warnings, true)?
}

fn decode(
    mut cells: Cells<'_>,
    warnings: &mut Vec<&'static str>,
    repairing: bool,
) -> Result<Result<StoredMessage, StoreError>, StoreError> {
    let role = cells.text("role")?.unwrap_or_default();
    let content = content(cells.get("content")?, warnings)?;
    let tool_calls_warning = if repairing {
        "Failed to deserialize repaired tool_calls, falling back to []"
    } else {
        NO_TOOL_CALLS
    };
    let tool_calls = tool_calls(&mut cells, warnings, tool_calls_warning)?;
    if repairing && tool_calls.is_empty() && is_truthy(cells.get("tool_calls")?) {
        cells.keep(
            "tool_calls",
            StoredValue::Json(Json::from_iter::<[Json; 0]>([])),
        );
    }
    let is_assistant = role == "assistant";
    let mut body = OtherMessage {
        role: role.into(),
        content,
        tool_calls,
        finish_reason: cells.text("finish_reason")?,
        token_count: cells.integer("token_count")?,
        call_id: cells.text("tool_call_id")?.map(ToolCallId::from),
        tool_name: cells.text("tool_name")?,
        effect: cells.text("effect_disposition")?.map(Effect::from),
        reasoning: Reasoning::default(),
    };
    let timestamp = timestamp(&mut cells)?;
    let uid = cells.id("message_uid")?;
    let details = MessageDetails {
        platform_message_id: cells.id("platform_message_id")?,
        observed: cells.flag("observed")?,
        compressed_summary: cells.flag("_compressed_summary")?,
        api_content: cells.text("api_content")?,
        display_kind: cells.text("display_kind")?,
        display_metadata: display_metadata(&mut cells, warnings)?,
    };
    if !repairing || is_assistant {
        let mut sidecar = |cells: &mut Cells<'_>, column, warning| {
            if repairing {
                let cell = cells.get(column)?;
                if !is_truthy(cell) {
                    return Ok::<_, StoreError>(None);
                }
                let json = json::or_warn(json::from_cell(cell), || warnings.push(warning))?;
                Ok(Some(ProviderJson::Value(
                    json.unwrap_or_else(|| Json::from(serde_json::Value::Null)),
                )))
            } else {
                Ok(provider_json(cells, column)?)
            }
        };
        body.reasoning = Reasoning {
            text: cells.text("reasoning")?,
            content: cells.text("reasoning_content")?,
            details: sidecar(
                &mut cells,
                "reasoning_details",
                "Failed to deserialize repaired reasoning_details, falling back to None",
            )?,
            codex_reasoning_items: sidecar(
                &mut cells,
                "codex_reasoning_items",
                "Failed to deserialize repaired codex_reasoning_items, falling back to None",
            )?,
            codex_message_items: sidecar(
                &mut cells,
                "codex_message_items",
                "Failed to deserialize repaired codex_message_items, falling back to None",
            )?,
        };
    }
    let links = message_links(&mut cells)?;
    Ok(cells.row_id().map(|id| StoredMessage {
        id,
        body: body.into_role_type(),
        timestamp,
        uid,
        details,
        links,
        unusual: cells.into_unusual(),
    }))
}

pub(super) fn message_links(cells: &mut Cells<'_>) -> rusqlite::Result<MessageLinks> {
    Ok(MessageLinks {
        absorbed: links(cells, "absorbed_message_uids")?,
        tool_calls: links(cells, "tool_call_uids")?,
        answered_call: cells.id("tool_call_uid")?,
    })
}

/// The content in its cell. A damaged one adds a line for the log.
pub(crate) fn content(
    cell: ValueRef<'_>,
    warnings: &mut Vec<&'static str>,
) -> Result<Content, JsonError> {
    Ok(match cell {
        ValueRef::Null => Content::Empty,
        ValueRef::Integer(number) => Json::from(number).into(),
        ValueRef::Real(number) => Json::from(number).into(),
        ValueRef::Text(text) => {
            content_from_text(String::from_utf8_lossy(text).into_owned(), warnings)?
        }
        ValueRef::Blob(bytes) => Content::Bytes(bytes.to_vec()),
    })
}

pub(super) const NO_TOOL_CALLS: &str =
    "Failed to deserialize tool_calls in get_messages, falling back to []";

/// The calls, if the cell has a list with some. Hermes gives each other JSON as it is, and an empty list for text that
/// is no JSON.
fn tool_calls(
    cells: &mut Cells<'_>,
    warnings: &mut Vec<&'static str>,
    warning: &'static str,
) -> Result<Vec<ToolCall>, StoreError> {
    let column = "tool_calls";
    let cell = cells.get(column)?;
    if !is_truthy(cell) {
        cells.keep_cell(column, cell);
        return Ok(Vec::new());
    }
    let json = json::or_warn(json::from_cell(cell), || {
        warnings.push(warning);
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
    Ok(cells.text(column)?.map(ProviderJson::Text))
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
    let column = "display_metadata";
    let Some(metadata) = metadata(cells.get(column)?, warnings)? else {
        return Ok(JsonObject::default());
    };
    if metadata.is_empty() {
        cells.keep(column, StoredValue::Json((&metadata).into()));
    }
    Ok(metadata)
}

/// The object in the cell `display_metadata`. A damaged one adds a line for the log.
pub(crate) fn metadata(
    cell: ValueRef<'_>,
    warnings: &mut Vec<&'static str>,
) -> Result<Option<JsonObject>, JsonError> {
    const INVALID: &str = "Ignoring invalid display metadata on message row";

    let metadata = match cell {
        ValueRef::Null => return Ok(None),
        ValueRef::Text(_) => {
            let Some(metadata) = json::or_warn(json::from_cell(cell), || warnings.push(INVALID))?
            else {
                return Ok(None);
            };
            // An older Hermes put the JSON into a JSON text one time too often.
            match metadata.to_text() {
                Some(text) => {
                    match json::or_warn(Json::parse_wtf8(&text), || warnings.push(INVALID))? {
                        Some(metadata) => metadata.to_object(),
                        None => return Ok(None),
                    }
                }
                None => metadata.to_object(),
            }
        }
        _ => None,
    };
    if metadata.is_none() {
        warnings.push("Ignoring non-object display metadata on message row");
    }
    Ok(metadata)
}
