//! A chat from its row.

use ferrmes_types::{ModelConfig, Route, Session, SessionDetails, SessionId, Source};
use rusqlite::Row;
use serde_json::{Map, Value};
use tracing::warn_span;

use crate::{
    columns,
    hermes_format::{is_blank, json},
};

pub(super) fn session(id: &SessionId, row: &Row<'_>) -> rusqlite::Result<Session> {
    let _span = warn_span!("session", %id).entered();
    Ok(Session {
        id: id.clone(),
        source: columns::id(row, "source")?.unwrap_or_else(Source::unknown),
        created_source: columns::id(row, "created_source")?,
        details: SessionDetails {
            route: Route {
                session_key: columns::value(row, "session_key")?,
                user_id: columns::value(row, "user_id")?,
                chat_id: columns::value(row, "chat_id")?,
                chat_type: columns::value(row, "chat_type")?,
                thread_id: columns::value(row, "thread_id")?,
                display_name: columns::value(row, "display_name")?,
                origin: columns::json(row, "origin_json")?,
                transport_profile: columns::value(row, "transport_profile")?,
            },
            model: columns::value(row, "model")?,
            system_prompt: columns::value(row, "prompt_text")?,
            cwd: columns::value(row, "cwd")?,
            git_repo_root: columns::value(row, "git_repo_root")?,
            profile_name: columns::value(row, "profile_name")?,
        },
        model_config: columns::value(row, "model_config")?.map_or_else(
            || ModelConfig::Known(Map::new()),
            |text: String| model_config(&text),
        ),
        started_at: columns::timestamp(row, "started_at")?,
        ended_at: columns::timestamp(row, "ended_at")?,
        end_reason: columns::value(row, "end_reason")?,
        message_count: columns::value(row, "message_count")?.unwrap_or_default(),
        tool_call_count: columns::value(row, "tool_call_count")?.unwrap_or_default(),
    })
}

/// The settings from their text. JSON that is no object counts as no settings, as in Hermes.
fn model_config(text: &str) -> ModelConfig {
    if is_blank(text) {
        return ModelConfig::Known(Map::new());
    }
    match json::from_str(text) {
        Ok(Value::Object(config)) => ModelConfig::Known(config),
        Ok(_) => ModelConfig::Known(Map::new()),
        Err(_) => ModelConfig::Damaged,
    }
}
