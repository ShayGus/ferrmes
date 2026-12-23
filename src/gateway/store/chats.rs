//! The chats: who made them and with which settings, and what they used.

use chrono::{DateTime, Local};
use rusqlite::{Connection, OptionalExtension, Transaction, named_params, params};
use serde_json::{Map, Value, json};

use super::{StoreError, meta, queue, set_meta};
use crate::gateway::{
    config::Route,
    ids::{Generation, PrincipalId, ProfileId, Revision, SessionId},
    rpc::Refusal,
    usage::TurnUsage,
};

/// The value with this name says who made a chat and with which settings. Each chat of a client on this
/// computer has one.
const RECEIPT: &str = "gateway.local_policy.v1:";
/// The value with this name says that the chat was deleted. Its name is not free again.
const RETIRED: &str = "gateway.retired_session.v1.";
/// The client shows `local-` and 16 digits of a name.
const LENGTH_OF_SHORT_NAME: usize = 22;

/// A chat that a client asks for.
pub(in crate::gateway) struct NewChat {
    pub(in crate::gateway) id: SessionId,
    pub(in crate::gateway) principal: PrincipalId,
    pub(in crate::gateway) profile_id: ProfileId,
    pub(in crate::gateway) profile_name: String,
    /// The name of the request.
    pub(in crate::gateway) request_id: String,
    /// The kind of command that made the chat.
    pub(in crate::gateway) source: &'static str,
    /// The folder of the chat for the list of chats.
    pub(in crate::gateway) folder: Option<String>,
    /// The settings that the chat keeps.
    pub(in crate::gateway) policy: Value,
    /// Seconds from 1970.
    pub(in crate::gateway) created_at: f64,
}

/// A chat as it is in the file.
pub(in crate::gateway) struct StoredChat {
    pub(in crate::gateway) id: SessionId,
    /// The chat that has the messages now. Hermes makes a new one when it makes a long chat shorter.
    pub(in crate::gateway) transcript: SessionId,
    /// What the client asked for. A client that asks again with the same name must ask for the same.
    pub(in crate::gateway) request: Map<String, Value>,
    pub(in crate::gateway) source: String,
    pub(in crate::gateway) cwd: Option<String>,
    /// The settings that the chat keeps.
    pub(in crate::gateway) policy: Value,
    /// Seconds from 1970.
    pub(in crate::gateway) started_at: f64,
    pub(in crate::gateway) generation: Generation,
    pub(in crate::gateway) revision: Revision,
    pub(in crate::gateway) pending: Vec<queue::Admission>,
}

/// The name of the place where the messages of a chat come from and go to.
pub(in crate::gateway) fn route_name(id: &SessionId) -> String {
    format!("agent:main:local:dm:{id}")
}

/// Adds a chat. The same request a second time gives the first chat.
pub(in crate::gateway) fn create(
    change: &Transaction<'_>,
    chat: &NewChat,
) -> Result<StoredChat, Refusal> {
    if let Some(known) = load(change, &chat.id)? {
        return Ok(known);
    }
    if meta(change, &format!("{RETIRED}{}", chat.id))?.is_some() {
        return Err(Refusal::NotFound);
    }
    let origin = origin(chat);
    let entry = entry(chat, &origin);
    let route = route_name(&chat.id);
    change.execute(
        "INSERT INTO sessions (id, source, created_source, user_id, session_key, chat_id, chat_type, model,
             cwd, profile_name, origin_json, started_at)
         VALUES (:id, 'local', :source, :principal, :route, :id, 'dm', :model, :cwd, :profile, :origin,
             :started_at)",
        named_params! {
            ":id": chat.id, ":source": chat.source, ":principal": chat.principal, ":route": route,
            ":model": chat.policy["model"].as_str(), ":cwd": chat.folder, ":profile": chat.profile_name,
            ":origin": origin.to_string(), ":started_at": chat.created_at,
        },
    )?;
    change.execute(
        "INSERT INTO gateway_routing VALUES ('', ?, ?, ?)",
        params![route, entry.to_string(), chat.created_at],
    )?;
    let receipt = json!({
        "profile_id": chat.profile_id, "principal_id": chat.principal, "request_id": chat.request_id,
        "session_id": chat.id, "route": route, "entry": entry, "policy": chat.policy,
    });
    set_meta(
        change,
        &format!("{RECEIPT}{}", chat.id),
        &receipt.to_string(),
    )?;
    load(change, &chat.id)?.ok_or(Refusal::NotFound)
}

/// Reads a chat.
pub(in crate::gateway) fn load(
    base: &Connection,
    id: &SessionId,
) -> Result<Option<StoredChat>, StoreError> {
    let Some(receipt) = meta(base, &format!("{RECEIPT}{id}"))? else {
        return Ok(None);
    };
    let mut receipt: Value = serde_json::from_str(&receipt)?;
    let policy = receipt["policy"].take();
    let text = |name: &str| policy[name].as_str().map(str::to_owned);
    let transcript = receipt["lineage"]
        .as_array()
        .and_then(|lineage| lineage.last()?.as_str())
        .map_or_else(|| id.clone(), |last| last.to_owned().into());
    let numbers = base
        .query_row(
            "SELECT started_at, runtime_generation, runtime_revision FROM sessions WHERE id = ?",
            [id],
            |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?)),
        )
        .optional()?;
    let Some((started_at, generation, revision)) = numbers else {
        return Ok(None);
    };
    Ok(Some(StoredChat {
        id: id.clone(),
        transcript,
        request: serde_json::from_str(policy["request_json"].as_str().unwrap_or("{}"))?,
        source: text("source").unwrap_or_default(),
        cwd: text("cwd"),
        policy,
        started_at,
        generation,
        revision,
        pending: queue::open_messages(base, id)?,
    }))
}

/// Finds the full name of a chat. A person can use the short name that the client shows, and the name of the
/// part of a long chat that has its messages now.
pub(in crate::gateway) fn full_name(
    base: &Connection,
    name: &SessionId,
) -> Result<Option<SessionId>, StoreError> {
    let is_known = |name: &SessionId| -> rusqlite::Result<bool> {
        Ok(meta(base, &format!("{RECEIPT}{name}"))?.is_some())
    };
    if is_known(name)? {
        return Ok(Some(name.clone()));
    }
    if is_short(name.as_str()) {
        let mut same_start = base.prepare(
            "SELECT id FROM sessions WHERE id >= ?1 AND id < ?1 || 'g' ORDER BY id LIMIT 2",
        )?;
        let found: Vec<SessionId> = same_start
            .query_map([name], |row| row.get(0))?
            .collect::<Result<_, _>>()?;
        return match <[SessionId; 1]>::try_from(found) {
            Ok([only]) if is_known(&only)? => Ok(Some(only)),
            _ => Ok(None),
        };
    }
    Ok(base
        .query_row(
            "SELECT json_extract(value, '$.session_id') FROM state_meta
             WHERE key GLOB 'gateway.local_policy.v1:*' AND
                 CAST(CASE WHEN json_valid(value) THEN json_extract(value, '$.entry.session_id') END AS TEXT) = ?",
            [name],
            |row| row.get(0),
        )
        .optional()?)
}

fn is_short(name: &str) -> bool {
    let is_digit = |letter: char| matches!(letter, '0'..='9' | 'a'..='f');
    name.len() == LENGTH_OF_SHORT_NAME
        && name
            .strip_prefix("local-")
            .is_some_and(|digits| digits.chars().all(is_digit))
}

/// The text of the chat changed.
pub(super) fn count_change(change: &Transaction<'_>, id: &SessionId) -> rusqlite::Result<()> {
    change.execute(
        "UPDATE sessions SET runtime_revision = runtime_revision + 1 WHERE id = ?",
        [id],
    )?;
    Ok(())
}

/// A turn starts, so the chat is open again if it was closed.
pub(in crate::gateway) fn reopen(change: &Transaction<'_>, id: &SessionId) -> rusqlite::Result<()> {
    change.execute(
        "UPDATE sessions SET ended_at = NULL, end_reason = NULL WHERE id = ? AND ended_at IS NOT NULL",
        [id],
    )?;
    Ok(())
}

/// Adds the tokens of a turn to those of its chat.
pub(in crate::gateway) fn add_usage(
    change: &Transaction<'_>,
    id: &SessionId,
    route: &Route,
    used: TurnUsage,
    now: f64,
) -> Result<(), StoreError> {
    if used.answers == 0 {
        return Ok(());
    }
    let number = |count: u64| i64::try_from(count).unwrap_or(i64::MAX);
    let values = named_params! {
        ":id": id, ":model": route.model, ":provider": route.provider, ":base_url": route.base_url,
        ":answers": number(used.answers), ":input": number(used.tokens.input()),
        ":output": number(used.tokens.completion_tokens),
        ":cache_read": number(used.tokens.cache_read_tokens),
        ":cache_write": number(used.tokens.cache_write_tokens),
        ":reasoning": number(used.tokens.reasoning_tokens), ":now": now,
    };
    change.execute(
        "INSERT INTO session_model_usage (session_id, model, billing_provider, billing_base_url,
             api_call_count, input_tokens, output_tokens, cache_read_tokens, cache_write_tokens,
             reasoning_tokens, cost_status, cost_source, first_seen, last_seen)
         VALUES (:id, :model, :provider, :base_url, :answers, :input, :output, :cache_read, :cache_write,
             :reasoning, 'unknown', 'none', :now, :now)
         ON CONFLICT DO UPDATE SET api_call_count = api_call_count + excluded.api_call_count,
             input_tokens = input_tokens + excluded.input_tokens,
             output_tokens = output_tokens + excluded.output_tokens,
             cache_read_tokens = cache_read_tokens + excluded.cache_read_tokens,
             cache_write_tokens = cache_write_tokens + excluded.cache_write_tokens,
             reasoning_tokens = reasoning_tokens + excluded.reasoning_tokens, last_seen = excluded.last_seen",
        values,
    )?;
    change.execute(
        "UPDATE sessions SET model = :model, billing_provider = COALESCE(billing_provider, :provider),
             billing_base_url = COALESCE(billing_base_url, :base_url),
             api_call_count = COALESCE(api_call_count, 0) + :answers,
             input_tokens = input_tokens + :input, output_tokens = output_tokens + :output,
             cache_read_tokens = cache_read_tokens + :cache_read,
             cache_write_tokens = cache_write_tokens + :cache_write,
             reasoning_tokens = reasoning_tokens + :reasoning,
             estimated_cost_usd = COALESCE(estimated_cost_usd, 0), cost_status = 'unknown',
             cost_source = 'none', last_activity_at = :now, last_activity_provenance = 'unknown'
         WHERE id = :id",
        values,
    )?;
    Ok(())
}

/// Writes how full the chat was with the last answer. Hermes keeps this in its list of places, `sessions`.
pub(in crate::gateway) fn note_size(
    change: &Transaction<'_>,
    folder: &str,
    id: &SessionId,
    last_prompt_tokens: u64,
    now: f64,
) -> Result<(), StoreError> {
    let route = route_name(id);
    let place = |scope: &str| -> rusqlite::Result<Option<String>> {
        change
            .query_row(
                "SELECT entry_json FROM gateway_routing WHERE scope = ? AND session_key = ?",
                [scope, &route],
                |row| row.get(0),
            )
            .optional()
    };
    let Some(entry) = place(folder)?.map_or_else(|| place(""), |entry| Ok(Some(entry)))? else {
        return Ok(());
    };
    let mut entry: Value = serde_json::from_str(&entry)?;
    entry["last_prompt_tokens"] = last_prompt_tokens.into();
    entry["updated_at"] = local_time(now).into();
    change.execute(
        "INSERT INTO gateway_routing VALUES (?1, ?2, ?3, ?4)
         ON CONFLICT DO UPDATE SET entry_json = ?3, updated_at = ?4",
        params![folder, route, entry.to_string(), now],
    )?;
    Ok(())
}

fn origin(chat: &NewChat) -> Value {
    json!({
        "platform": "local", "chat_id": chat.id, "chat_name": null, "chat_type": "dm",
        "user_id": chat.principal, "user_name": null, "thread_id": null, "chat_topic": null,
    })
}

/// The place of the chat in the list of Hermes. The numbers of the tokens are only in the chat itself.
fn entry(chat: &NewChat, origin: &Value) -> Value {
    let now = local_time(chat.created_at);
    json!({
        "session_key": route_name(&chat.id), "session_id": chat.id, "created_at": now, "updated_at": now,
        "display_name": null, "platform": "local", "chat_type": "dm", "metadata": {}, "input_tokens": 0,
        "output_tokens": 0, "cache_read_tokens": 0, "cache_write_tokens": 0, "total_tokens": 0,
        "last_prompt_tokens": 0, "estimated_cost_usd": 0.0, "cost_status": "unknown",
        "expiry_finalized": false, "suspended": false, "resume_pending": false, "resume_reason": null,
        "yolo": false, "yolo_toggle": null, "last_resume_marked_at": null, "active_turn_token": null,
        "active_turn_started_at": null, "is_fresh_reset": false, "was_auto_reset": false,
        "auto_reset_reason": null, "reset_had_activity": false, "prev_session_id": null, "origin": origin,
    })
}

/// The time of this computer without its zone, as Hermes writes it here. `now` is in seconds from 1970.
#[expect(
    clippy::cast_possible_truncation,
    reason = "a time of today has less digits than fit"
)]
fn local_time(now: f64) -> String {
    let time = DateTime::from_timestamp_micros((now * 1e6).round() as i64).unwrap_or_default();
    let time = time.with_timezone(&Local);
    time.format("%Y-%m-%dT%H:%M:%S%.6f").to_string()
}
