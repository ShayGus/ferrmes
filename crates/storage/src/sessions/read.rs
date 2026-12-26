//! A chat from its row.

use ferrmes_types::{
    Json, JsonError, JsonObject, ModelConfig, Route, Session, SessionDetails, SessionId,
    SessionUsage, Source, StoredValue, Timestamp,
};
use rusqlite::{Row, types::ValueRef};
use tracing::warn;

use crate::{
    StoreError,
    columns::{Cells, is_truthy},
    hermes_format::{
        cell_to_f64, cell_to_int, check_integer, for_sqlite, is_blank, json, repr::cell_repr,
    },
};

pub(super) fn session(id: &SessionId, row: &Row<'_>) -> Result<Session, StoreError> {
    let mut cells = Cells::new(row)?;
    let model_config = model_config(&cells)?;
    let started_at = time(&cells, "started_at", id)?.unwrap_or_default();
    let ended_at = time(&cells, "ended_at", id)?;
    for column in [
        "git_metadata_generation",
        "compression_fallback_streak",
        "compression_ineffective_count",
        "compression_overload_streak",
        "rewind_count",
        "transcript_revision",
        "runtime_revision",
        "runtime_generation",
    ] {
        check_integer(cells.get(column)?)?;
    }
    Ok(Session {
        id: id.clone(),
        source: source(&mut cells)?,
        created_source: cells.id("created_source")?,
        details: SessionDetails {
            route: Route {
                session_key: cells.text("session_key")?,
                user_id: cells.text("user_id")?,
                chat_id: cells.text("chat_id")?,
                chat_type: cells.text("chat_type")?,
                thread_id: cells.text("thread_id")?,
                display_name: cells.text("display_name")?,
                origin: origin(&mut cells)?,
                transport_profile: cells.text("transport_profile")?,
            },
            model: cells.text("model")?,
            system_prompt: cells.text("system_prompt")?,
            cwd: cells.text("cwd")?,
            git_repo_root: cells.text("git_repo_root")?,
            profile_name: cells.text("profile_name")?,
        },
        model_config,
        started_at,
        ended_at,
        end_reason: cells.text("end_reason")?,
        message_count: cells.integer("message_count")?,
        tool_call_count: cells.integer("tool_call_count")?,
        revision: counter(&cells, "runtime_revision")?,
        generation: counter(&cells, "runtime_generation")?,
        usage: SessionUsage {
            input: cells.integer("input_tokens")?.unwrap_or(0),
            output: cells.integer("output_tokens")?.unwrap_or(0),
            cache_read: cells.integer("cache_read_tokens")?.unwrap_or(0),
            cache_write: cells.integer("cache_write_tokens")?.unwrap_or(0),
            reasoning: cells.integer("reasoning_tokens")?.unwrap_or(0),
            calls: cells.integer("api_call_count")?.unwrap_or(0),
        },
        unusual: cells.into_unusual(),
    })
}

/// A number of the gateway. Hermes takes an empty value as zero.
fn counter(cells: &Cells<'_>, column: &str) -> Result<i64, StoreError> {
    if !is_truthy(cells.get(column)?) {
        return Ok(0);
    }
    for_sqlite(cell_to_int(cells.get(column)?)?)
}

/// Hermes gives an empty text for each empty value.
fn source(cells: &mut Cells<'_>) -> rusqlite::Result<Option<Source>> {
    if is_truthy(cells.get("source")?) {
        cells.id("source")
    } else {
        Ok(None)
    }
}

/// What the chat app said about the chat. Hermes says nothing about a value that is no object.
fn origin(cells: &mut Cells<'_>) -> rusqlite::Result<JsonObject> {
    let ValueRef::Text(_) = cells.get("origin_json")? else {
        return Ok(JsonObject::default());
    };
    let origin = json::from_cell(cells.get("origin_json")?);
    let Some(origin) = origin.ok().and_then(|origin| origin.to_object()) else {
        return Ok(JsonObject::default());
    };
    if origin.is_empty() {
        cells.keep("origin_json", StoredValue::Json((&origin).into()));
    }
    Ok(origin)
}

/// The settings from their text. A value that is no text, and JSON that is no object, count as no settings.
fn model_config(cells: &Cells<'_>) -> Result<ModelConfig, StoreError> {
    let text = cells.get("model_config")?.as_str().unwrap_or_default();
    if is_blank(text) {
        return Ok(ModelConfig::Known(JsonObject::default()));
    }
    match Json::parse(text) {
        Ok(config) => Ok(ModelConfig::Known(config.to_object().unwrap_or_default())),
        Err(JsonError::Syntax { .. }) => Ok(ModelConfig::Damaged),
        Err(error) => Err(error.into()),
    }
}

/// A time of the chat. `None` if the cell is empty or damaged.
fn time(
    cells: &Cells<'_>,
    column: &'static str,
    id: &SessionId,
) -> rusqlite::Result<Option<Timestamp>> {
    let cell = cells.get(column)?;
    if matches!(cell, ValueRef::Null | ValueRef::Text(b"")) {
        return Ok(None);
    }
    let time = cell_to_f64(cell)
        .map(Timestamp::from_secs_f64)
        .filter(|time| time.is_trusted());
    if time.is_none() {
        let value = cell_repr(cell);
        warn!(target: "persistence.core.conventions", "Ignoring corrupt {column} {value} on session {id}");
    }
    Ok(time)
}
