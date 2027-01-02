//! The chats with a person at this computer, and their turns. Only the gateway makes them.

use std::{collections::BTreeMap, time::Duration};

use ferrmes_types::{
    BatchMessage, Json, JsonObject, NewSession, Route, Session, SessionId, Timestamp,
};
use rusqlite::{OptionalExtension, Transaction, named_params};

use super::{
    RESET_FROM, check_not_retired,
    leases::earlier_parts,
    turns::{self, TurnInput, TurnOutcome},
};
use crate::{
    Reader, Store, StoreError,
    messages::{check_open, turn::add_stop_note},
};

/// In `state_meta`, before the name of the first row of a chat: the settings of the chat, and all its rows.
pub(super) const POLICY_PREFIX: &str = "gateway.local_policy.v1:";

const CREATE: &str = include_str!("create_local.sql");
const ADD_USAGE: &str = include_str!("usage.sql");
const ADD_TASK_USAGE: &str = include_str!("task_usage.sql");
const RESET: &str = include_str!("reset.sql");
/// Counts the new starts of a place, for example of the direct chat with a person.
pub(super) const COUNT_RESET: &str =
    "INSERT INTO conversation_generations (source, session_key, generation)
     SELECT trim(source), trim(session_key), 1 FROM sessions
     WHERE id = ? AND trim(source) != '' AND trim(session_key) != ''
     ON CONFLICT (source, session_key) DO UPDATE SET generation = generation + 1";
const SET_ROUTE: &str = include_str!("set_route.sql");
/// The part after another one, see [`RESET_FROM`].
const NEXT_PART: &str = "SELECT id FROM sessions WHERE parent_session_id = ?1
         AND CASE WHEN json_valid(model_config) THEN model_config ->> '$._reset_from' END = ?1
     ORDER BY started_at DESC, rowid DESC LIMIT 1";
/// The reason for the end of a part when the chat starts new.
const RESET_END: &str = "session_reset";
/// How long a write without a limit of its own waits for another program (`_WRITE_PATIENCE_S` in Hermes).
pub(crate) const WAIT: Duration = Duration::from_secs(20);

/// What the answers of one turn used, and the model server that gave them.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TurnUsage {
    pub model: String,
    pub provider: String,
    pub base_url: String,
    /// The number of answers.
    pub calls: u64,
    /// The tokens of the questions that did not come from the cache of the model server or go into it.
    pub input: u64,
    pub output: u64,
    pub cache_read: u64,
    pub cache_write: u64,
    pub reasoning: u64,
}

/// The part of a chat that starts new.
#[derive(Clone, Debug, PartialEq)]
pub struct NextPart {
    pub id: SessionId,
    /// The kind of program that made the chat.
    pub source: String,
    /// The folder in which the chat works. The part before it can have another one, for the lists.
    pub cwd: Option<String>,
    pub model: Option<String>,
    pub started_at: Timestamp,
}

/// The open record and route entry Hermes writes beside a new local chat.
#[derive(Clone, Copy, Debug)]
pub struct NewReceipt<'a> {
    pub receipt: &'a str,
    pub route: &'a str,
    pub entry: &'a str,
}

/// One consistent read of a local chat: its parts, its open record, and any lineage fault.
#[derive(Clone, Debug)]
pub enum LocalChat {
    /// The requested session row does not exist in `sessions`.
    Gone,
    /// The row exists, but has no local `chat_id` or its first part is missing.
    NotLocal,
    /// The part chain is broken or does not contain the requested row.
    Broken,
    Found {
        parts: Vec<Session>,
        receipt: Option<String>,
        lineage: Option<&'static str>,
    },
}

/// Formats a Unix timestamp as naive local time (`YYYY-MM-DDTHH:MM:SS.ffffff`), as Hermes
/// `datetime.now().isoformat()` in `gateway/session_lifecycle.py:25`.
#[must_use]
pub fn iso_local(seconds: f64) -> String {
    iso_local_in(seconds, &chrono::Local)
}

/// Formats a Unix timestamp as naive wall-clock time in `tz`.
#[must_use]
pub fn iso_local_in<Tz: chrono::TimeZone>(seconds: f64, tz: &Tz) -> String
where
    Tz::Offset: std::fmt::Display,
{
    let whole = seconds.floor();
    // A chat start fits in `i64` seconds. The fraction is under one second and not negative.
    #[expect(
        clippy::cast_possible_truncation,
        reason = "a chat start fits in i64 seconds"
    )]
    let secs = whole as i64;
    #[expect(
        clippy::cast_possible_truncation,
        reason = "the fraction is under one second"
    )]
    #[expect(clippy::cast_sign_loss, reason = "the fraction is not negative")]
    let micros = ((seconds - whole) * 1_000_000.0).round() as u32;
    let (secs, micros) = if micros >= 1_000_000 {
        (secs.saturating_add(1), 0)
    } else {
        (secs, micros)
    };
    let utc = chrono::DateTime::from_timestamp(secs, micros.saturating_mul(1_000))
        .unwrap_or(chrono::DateTime::UNIX_EPOCH);
    utc.with_timezone(tz)
        .format("%Y-%m-%dT%H:%M:%S%.6f")
        .to_string()
}

impl Store {
    /// Saves a new chat of a client of the gateway. Returns `false` if the chat is there already, and then changes
    /// nothing. `receipt` is the open record Hermes keeps for the chat, written only when this call inserts it.
    ///
    /// # Errors
    ///
    /// If the chat was deleted, or if the file does not work.
    pub fn create_local_session(
        &mut self,
        session: &NewSession,
        started_at: Timestamp,
        receipt: Option<&NewReceipt<'_>>,
        refuse: impl Fn() -> bool,
    ) -> Result<bool, StoreError> {
        let details = &session.details;
        let route = &details.route;
        let profile = self.profile_for_new_chat(details.profile_name.as_deref());
        self.write_for(WAIT, |tx| {
            // The lock is held. A stop that began while this waited must not insert the chat.
            if refuse() {
                return Ok(false);
            }
            check_not_retired(tx, &session.id)?;
            let added = tx.prepare_cached(CREATE)?.execute(named_params! {
                ":id": session.id.as_str(),
                ":source": session.source.as_str(),
                ":user_id": route.user_id,
                ":session_key": route.session_key,
                ":chat_id": route.chat_id,
                ":chat_type": route.chat_type,
                ":model": details.model,
                ":cwd": details.cwd,
                ":profile_name": profile,
                ":origin_json": sorted_and_dense(&route.origin),
                ":started_at": started_at.as_secs_f64(),
            })?;
            // A chat that is already there keeps the record written with it.
            if added > 0
                && let Some(receipt) = receipt
            {
                let key = format!("{POLICY_PREFIX}{}", session.id);
                crate::schema::meta::set(tx, &key, receipt.receipt)?;
                write_route(tx, receipt.route, receipt.entry, started_at.as_secs_f64())?;
            }
            Ok(added > 0)
        })
    }

    /// Checks that the file can take a message for this chat now. `part` is its newest part.
    ///
    /// # Errors
    ///
    /// If the chat is missing, or if the file does not work.
    pub fn check_session(&mut self, chat: &SessionId, part: &SessionId) -> Result<(), StoreError> {
        self.write_for(WAIT, |tx| {
            // The subquery finds a file without its messages.
            let mut query = tx.prepare_cached(
                "SELECT EXISTS (SELECT 1 FROM messages WHERE session_id = sessions.id) FROM sessions WHERE id = ?",
            )?;
            for id in [chat, part] {
                if !query.exists([id.as_str()])? {
                    return Err(StoreError::NoSession(id.clone()));
                }
            }
            Ok(())
        })
    }

    /// Starts the turn for `input`, and returns its number. The newest `part` of the chat goes on if it ended. `before` is
    /// how the turn before this one ended: the file could have refused that end.
    ///
    /// # Errors
    ///
    /// [`StoreError::LostTurn`] if the chat has a turn that nobody ended, if the chat is missing, or if the file does not
    /// work.
    pub fn start_turn(
        &mut self,
        chat: &SessionId,
        part: &SessionId,
        input: &TurnInput,
        before: Option<TurnOutcome>,
    ) -> Result<i64, StoreError> {
        self.write_for(WAIT, |tx| {
            if turns::has_lost(tx, chat)? {
                return Err(StoreError::LostTurn);
            }
            let has_ended = tx
                .prepare_cached("SELECT end_reason IS NOT NULL FROM sessions WHERE id = ?")?
                .query_row([part.as_str()], |row| row.get(0))
                .optional()?;
            if has_ended.ok_or_else(|| StoreError::NoSession(part.clone()))? {
                open_again(tx, part.as_str())?;
            }
            let generation = count(tx, chat, "runtime_generation")?;
            turns::begin(tx, chat, generation, input, before)?;
            Ok(generation)
        })
    }

    /// Adds what a turn used to the newest `part` of its chat.
    ///
    /// # Errors
    ///
    /// If the file does not work.
    pub fn add_usage(&mut self, part: &SessionId, usage: &TurnUsage) -> Result<(), StoreError> {
        self.write_for(WAIT, |tx| Ok(add_usage(tx, part, usage)?))
    }

    /// Adds what a question beside the turns used, such as the one for a title. The numbers of the chat stay.
    ///
    /// # Errors
    ///
    /// If the file does not work.
    pub fn add_task_usage(
        &mut self,
        part: &SessionId,
        task: &str,
        usage: &TurnUsage,
    ) -> Result<(), StoreError> {
        self.write_for(WAIT, |tx| {
            tx.prepare_cached(ADD_TASK_USAGE)?.execute(named_params! {
                ":id": part.as_str(),
                ":task": task,
                ":model": usage.model,
                ":provider": usage.provider,
                ":base_url": usage.base_url,
                ":calls": usage.calls,
                ":input": usage.input,
                ":output": usage.output,
                ":cache_read": usage.cache_read,
                ":cache_write": usage.cache_write,
                ":reasoning": usage.reasoning,
                ":now": Timestamp::now().as_secs_f64(),
            })?;
            Ok(())
        })
    }

    /// Writes the route of the chat into its newest `part`.
    ///
    /// # Errors
    ///
    /// If the file does not work.
    pub fn set_route(
        &mut self,
        chat: &SessionId,
        part: &SessionId,
        route: &Route,
    ) -> Result<(), StoreError> {
        let profile = self.store_owner();
        self.write_for(WAIT, |tx| {
            tx.prepare_cached(SET_ROUTE)?.execute(named_params! {
                ":chat": chat.as_str(),
                ":part": part.as_str(),
                ":session_key": route.session_key,
                ":user_id": route.user_id,
                ":chat_id": route.chat_id,
                ":chat_type": route.chat_type,
                ":thread_id": route.thread_id,
                ":origin": Json::from(&route.origin).as_str(),
                ":profile": profile,
            })?;
            Ok(())
        })
    }

    /// Ends the turn of a message, and returns the number of changes of the chat. If the gateway stopped the turn, the
    /// newest `part` of the chat gets a note about it, with the last row before the turn. The note takes the place of
    /// another one of the turn.
    ///
    /// # Errors
    ///
    /// If the chat is missing, or if the file does not work.
    pub fn end_turn(
        &mut self,
        chat: &SessionId,
        part: &SessionId,
        (admission, outcome): (&str, TurnOutcome),
        stop_note: Option<&(i64, BatchMessage)>,
    ) -> Result<i64, StoreError> {
        self.write_for(WAIT, |tx| {
            if let Some((last_row, note)) = stop_note {
                add_stop_note(tx, part, *last_row, note)?;
            }
            turns::end(tx, admission, outcome)?;
            count(tx, chat, "runtime_revision")
        })
    }

    /// Starts a chat new: the newest `part` ends and keeps its messages, and `next` is the newest part from now on.
    /// Returns the number of turns and the number of changes of the chat, which both count this.
    ///
    /// # Errors
    ///
    /// If the chat is missing, if it goes on in another one, or if the file does not work.
    pub fn reset_local_session(
        &mut self,
        chat: &SessionId,
        part: &SessionId,
        next: &NextPart,
    ) -> Result<(i64, i64), StoreError> {
        let config = JsonObject::from_iter([(RESET_FROM.into(), Json::from(part.as_str()))]);
        let store_profile = self.profile_for_new_chat(None);
        self.write_for(WAIT, |tx| {
            check_open(tx, part)?;
            let (created, profile): (Option<String>, Option<String>) = tx
                .prepare_cached("SELECT created_source, profile_name FROM sessions WHERE id = ?")?
                .query_row([part.as_str()], |row| Ok((row.get(0)?, row.get(1)?)))?;
            let created_source =
                created_surface(created.as_deref()).or_else(|| created_surface(Some(&next.source)));
            let profile_name = filled(profile.as_deref()).or(filled(store_profile.as_deref()));
            let added = tx.prepare_cached(RESET)?.execute(named_params! {
                ":next": next.id.as_str(),
                ":part": part.as_str(),
                ":source": next.source,
                ":created_source": created_source,
                ":cwd": next.cwd,
                ":model": next.model,
                ":model_config": Json::from(&config).as_str(),
                ":profile_name": profile_name,
                ":started_at": next.started_at.as_secs_f64(),
            })?;
            if added == 0 {
                return Err(StoreError::NoSession(part.clone()));
            }
            tx.prepare_cached("UPDATE sessions SET ended_at = ?, end_reason = ? WHERE id = ?")?
                .execute((Timestamp::now().as_secs_f64(), RESET_END, part.as_str()))?;
            // Hermes moves the open record to the new part in the same write.
            advance_local_target(
                tx,
                chat.as_str(),
                part.as_str(),
                next.id.as_str(),
                next.started_at,
            )?;
            tx.prepare_cached(COUNT_RESET)?.execute([part.as_str()])?;
            let generation = count(tx, chat, "runtime_generation")?;
            Ok((generation, count(tx, chat, "runtime_revision")?))
        })
    }
}

/// Writes the route entry Hermes keeps beside a new open record.
fn write_route(
    tx: &Transaction<'_>,
    route: &str,
    entry: &str,
    updated_at: f64,
) -> Result<(), StoreError> {
    tx.prepare_cached(
        "INSERT INTO gateway_routing (scope, session_key, entry_json, updated_at) VALUES ('', ?, ?, ?)",
    )?
    .execute((route, entry, updated_at))?;
    Ok(())
}

/// Moves the open record to the part a reset just added, as Hermes `advance_local_target`
/// (`persistence/sqlite/conversation/_store/local_lineage.py:55`) and `reset_local_session`
/// (`gateway/session_local_recovery.py:524`). A chat with no record and a name that is not `local-`
/// is left as it is.
fn advance_local_target(
    tx: &Transaction<'_>,
    chat: &str,
    parent: &str,
    child: &str,
    reset_at: Timestamp,
) -> Result<(), StoreError> {
    let key = format!("{POLICY_PREFIX}{chat}");
    let Some(raw) = crate::schema::meta::get(tx, &key)? else {
        if chat.starts_with("local-") {
            return Err(StoreError::NotWritable("storage_unavailable".to_owned()));
        }
        return Ok(());
    };
    let mut receipt: serde_json::Value =
        serde_json::from_str(&raw).map_err(|error| StoreError::NotWritable(error.to_string()))?;
    let (user, session_key): (Option<String>, Option<String>) = tx.query_row(
        "SELECT user_id, session_key FROM sessions WHERE id = ?",
        [parent],
        |row| Ok((row.get(0)?, row.get(1)?)),
    )?;
    let same = receipt
        .get("session_id")
        .and_then(serde_json::Value::as_str)
        == Some(chat)
        && receipt
            .pointer("/entry/session_id")
            .and_then(serde_json::Value::as_str)
            == Some(parent)
        && receipt
            .get("principal_id")
            .and_then(serde_json::Value::as_str)
            == user.as_deref()
        && receipt.get("route").and_then(serde_json::Value::as_str) == session_key.as_deref();
    if !same {
        return Err(StoreError::NotWritable("storage_unavailable".to_owned()));
    }
    let Some(route) = receipt
        .get("route")
        .and_then(serde_json::Value::as_str)
        .map(str::to_owned)
    else {
        return Err(StoreError::NotWritable("storage_unavailable".to_owned()));
    };
    let routed: Option<String> = tx
        .prepare_cached(
            "SELECT entry_json FROM gateway_routing WHERE scope = '' AND session_key = ?",
        )?
        .query_row([route.as_str()], |row| row.get(0))
        .optional()?;
    let Some(routed) = routed else {
        return Err(StoreError::NotWritable("admission_conflict".to_owned()));
    };
    let old_entry: serde_json::Value = serde_json::from_str(&routed)
        .map_err(|error| StoreError::NotWritable(error.to_string()))?;
    if old_entry
        .get("session_id")
        .and_then(serde_json::Value::as_str)
        != Some(parent)
    {
        return Err(StoreError::NotWritable("admission_conflict".to_owned()));
    }
    let when = iso_local(reset_at.as_secs_f64());
    let entry = reset_entry(&route, child, &when, &old_entry);
    receipt["entry"] = entry.clone();
    let mut lineage = receipt
        .get("lineage")
        .and_then(serde_json::Value::as_array)
        .cloned()
        .unwrap_or_else(|| vec![serde_json::Value::String(chat.to_owned())]);
    lineage.push(serde_json::Value::String(child.to_owned()));
    receipt["lineage"] = serde_json::Value::Array(lineage);
    if lineage_warning_value(tx, &receipt)?.is_some() {
        return Err(StoreError::NotWritable("storage_unavailable".to_owned()));
    }
    let text = serde_json::to_string(&sort_value(&receipt))
        .map_err(|error| StoreError::NotWritable(error.to_string()))?;
    let entry_text = serde_json::to_string(&sort_value(&entry))
        .map_err(|error| StoreError::NotWritable(error.to_string()))?;
    crate::schema::meta::set(tx, &key, &text)?;
    tx.prepare_cached(
        "UPDATE gateway_routing SET entry_json = ? WHERE scope = '' AND session_key = ?",
    )?
    .execute((entry_text, route))?;
    Ok(())
}

/// The fresh `SessionEntry` Hermes writes on a reset (`gateway/session_local_recovery.py:524`).
fn reset_entry(
    route: &str,
    child: &str,
    when: &str,
    old_entry: &serde_json::Value,
) -> serde_json::Value {
    let origin = old_entry
        .get("origin")
        .cloned()
        .unwrap_or(serde_json::Value::Null);
    let platform = old_entry
        .get("platform")
        .cloned()
        .unwrap_or(serde_json::Value::Null);
    let chat_type = old_entry
        .get("chat_type")
        .cloned()
        .unwrap_or_else(|| serde_json::Value::String("dm".to_owned()));
    let display_name = old_entry
        .get("display_name")
        .cloned()
        .unwrap_or(serde_json::Value::Null);
    serde_json::json!({
        "active_turn_started_at": null,
        "active_turn_token": null,
        "auto_reset_reason": null,
        "cache_read_tokens": 0,
        "cache_write_tokens": 0,
        "chat_type": chat_type,
        "cost_status": "unknown",
        "created_at": when,
        "display_name": display_name,
        "estimated_cost_usd": 0.0,
        "expiry_finalized": false,
        "input_tokens": 0,
        "is_fresh_reset": true,
        "last_prompt_tokens": 0,
        "last_resume_marked_at": null,
        "metadata": {},
        "origin": origin,
        "output_tokens": 0,
        "platform": platform,
        "prev_session_id": null,
        "reset_had_activity": false,
        "resume_pending": false,
        "resume_reason": null,
        "session_id": child,
        "session_key": route,
        "suspended": false,
        "total_tokens": 0,
        "updated_at": when,
        "was_auto_reset": false,
        "yolo": false,
        "yolo_toggle": null,
    })
}

fn sort_value(value: &serde_json::Value) -> serde_json::Value {
    match value {
        serde_json::Value::Object(map) => {
            let mut keys: Vec<_> = map.keys().cloned().collect();
            keys.sort();
            let mut sorted = serde_json::Map::new();
            for key in keys {
                if let Some(item) = map.get(&key) {
                    sorted.insert(key, sort_value(item));
                }
            }
            serde_json::Value::Object(sorted)
        }
        serde_json::Value::Array(items) => {
            serde_json::Value::Array(items.iter().map(sort_value).collect())
        }
        other => other.clone(),
    }
}

impl Reader {
    /// Looks up the chat with [`Self::session`] (retrying short I/O errors and reporting a damaged
    /// database), then reads its parts, open record, and lineage check in one `read_once`
    /// transaction so a concurrent reset cannot split them across two snapshots.
    ///
    /// # Errors
    ///
    /// If the file does not work.
    pub fn open_local(&self, id: &SessionId) -> Result<LocalChat, StoreError> {
        if self.session(id)?.is_none() {
            return Ok(LocalChat::Gone);
        }
        self.read_once(|conn| {
            let tx = conn.unchecked_transaction()?;
            let Some(session) = super::session(&tx, id)? else {
                return Ok(LocalChat::Gone);
            };
            let Some(first) = session
                .details
                .route
                .chat_id
                .as_deref()
                .and_then(|chat| SessionId::new(chat).ok())
            else {
                return Ok(LocalChat::NotLocal);
            };
            let Some(parts) = parts_on(&tx, &first)? else {
                return Ok(LocalChat::Broken);
            };
            if parts.is_empty() {
                return Ok(LocalChat::NotLocal);
            }
            if !parts.iter().any(|part| part.id == *id) {
                return Ok(LocalChat::Broken);
            }
            let key = format!("{POLICY_PREFIX}{}", parts[0].id);
            let receipt = crate::schema::meta::get(&tx, &key)?;
            let lineage = receipt
                .as_deref()
                .map(|text| lineage_warning(&tx, text))
                .transpose()?
                .flatten();
            Ok(LocalChat::Found {
                parts,
                receipt,
                lineage,
            })
        })
    }
}

fn parts_on(
    conn: &rusqlite::Connection,
    first: &SessionId,
) -> Result<Option<Vec<Session>>, StoreError> {
    let mut next = conn.prepare_cached(NEXT_PART)?;
    let mut parts: Vec<Session> = Vec::new();
    let mut id = first.clone();
    while let Some(part) = super::session(conn, &id)? {
        let found = next.query_row([id.as_str()], |row| row.get::<_, String>(0));
        let found = found.optional()?.and_then(|id| SessionId::new(id).ok());
        let was_reset = part.end_reason.as_deref() == Some(RESET_END);
        parts.push(part);
        match found {
            None if !was_reset => return Ok(Some(parts)),
            // A damaged file can have a circle.
            Some(next) if was_reset && parts.iter().all(|part| part.id != next) => {
                id = next;
            }
            _ => return Ok(None),
        }
    }
    Ok(parts.is_empty().then_some(parts))
}

/// A known creating surface. `local` and `unknown` are none. `gui` is the desktop app.
fn created_surface(label: Option<&str>) -> Option<String> {
    match filled(label)? {
        "local" | "unknown" => None,
        "gui" => Some("desktop".to_owned()),
        other => Some(other.to_owned()),
    }
}

fn filled(value: Option<&str>) -> Option<&str> {
    value.filter(|text| !text.is_empty())
}

const LINEAGE_SHAPE: &str = "storage_unavailable at validate_local_lineage:22";
const LINEAGE_PAIR_ROW: &str = "storage_unavailable at validate_local_lineage:27";
const LINEAGE_PAIR_LINK: &str = "storage_unavailable at validate_local_lineage:34";

/// The warning Hermes logs when the open record's lineage does not match the file. `None` when it does.
fn lineage_warning(
    conn: &rusqlite::Connection,
    receipt: &str,
) -> Result<Option<&'static str>, StoreError> {
    let Ok(receipt) = serde_json::from_str::<serde_json::Value>(receipt) else {
        return Ok(None);
    };
    lineage_warning_value(conn, &receipt)
}

fn lineage_warning_value(
    conn: &rusqlite::Connection,
    receipt: &serde_json::Value,
) -> Result<Option<&'static str>, StoreError> {
    let Some(root) = receipt
        .get("session_id")
        .and_then(serde_json::Value::as_str)
    else {
        return Ok(Some(LINEAGE_SHAPE));
    };
    let tip = receipt
        .pointer("/entry/session_id")
        .and_then(serde_json::Value::as_str)
        .unwrap_or("");
    let lineage = receipt.get("lineage").and_then(serde_json::Value::as_array);
    let owned: Vec<String> = lineage.map_or_else(
        || vec![root.to_owned()],
        |items| {
            items
                .iter()
                .filter_map(serde_json::Value::as_str)
                .map(str::to_owned)
                .collect()
        },
    );
    let unique = owned.len()
        == owned
            .iter()
            .collect::<std::collections::BTreeSet<_>>()
            .len();
    if lineage.is_some_and(|items| items.len() != owned.len())
        || owned.is_empty()
        || !unique
        || owned.first().map(String::as_str) != Some(root)
        || owned.last().map(String::as_str) != Some(tip)
    {
        return Ok(Some(LINEAGE_SHAPE));
    }
    for pair in owned.windows(2) {
        let (parent, child) = (pair[0].as_str(), pair[1].as_str());
        let parent_end: Option<Option<String>> = conn
            .query_row(
                "SELECT end_reason FROM sessions WHERE id = ?",
                [parent],
                |row| row.get(0),
            )
            .optional()?;
        let child_row: Option<(Option<String>, Option<String>)> = conn
            .query_row(
                "SELECT parent_session_id, model_config FROM sessions WHERE id = ?",
                [child],
                |row| Ok((row.get(0)?, row.get(1)?)),
            )
            .optional()?;
        let (Some(parent_end), Some((parent_of_child, config))) = (parent_end, child_row) else {
            return Ok(Some(LINEAGE_PAIR_ROW));
        };
        if parent_of_child.as_deref() != Some(parent) {
            return Ok(Some(LINEAGE_PAIR_ROW));
        }
        let marked = config.as_deref().is_some_and(|text| {
            serde_json::from_str::<serde_json::Value>(text)
                .ok()
                .and_then(|value| {
                    value
                        .get("_reset_from")
                        .and_then(serde_json::Value::as_str)
                        .map(str::to_owned)
                })
                .as_deref()
                == Some(parent)
        });
        if parent_end.as_deref() != Some(RESET_END) || !marked {
            return Ok(Some(LINEAGE_PAIR_LINK));
        }
    }
    Ok(None)
}

/// Writes `_reset_from` into later chats of an older version, then the caller clears the end.
fn mark_later_chats(tx: &Transaction<'_>, part: &str) -> rusqlite::Result<()> {
    let mark = |name: &str| {
        format!(
            "json_extract(CASE WHEN json_valid(child.model_config) THEN child.model_config ELSE '{{}}' END, '$.{name}')"
        )
    };
    let reasons =
        "'session_reset', 'session_switch', 'idle', 'daily', 'suspended', 'resume_pending_expired'";
    let sql = format!(
        "UPDATE sessions AS child SET model_config = json_set(
            COALESCE(child.model_config, '{{}}'),
            '$._reset_from', child.parent_session_id)
         WHERE child.parent_session_id = ?1
           AND {reset} IS NULL
           AND {branch} IS NULL
           AND {delegate} IS NULL
           AND COALESCE(child.source, '') != 'tool'
           AND child.started_at >= (
               SELECT p.started_at FROM sessions p WHERE p.id = child.parent_session_id)
           AND EXISTS (
               SELECT 1 FROM sessions p
               WHERE p.id = child.parent_session_id
                 AND p.end_reason IN ({reasons})
                 AND child.session_key IS NOT NULL AND child.session_key != ''
                 AND child.session_key = p.session_key)",
        reset = mark("_reset_from"),
        branch = mark("_branched_from"),
        delegate = mark("_delegate_from"),
    );
    tx.execute(&sql, [part])?;
    Ok(())
}

/// The statement is from Hermes (MIT, see test-kit/HERMES-LICENSE).
const RETIRE_QUEUED: &str = "UPDATE messages SET active = 0 \
    WHERE session_id = ? AND role = 'user' AND active = 1 \
    AND COALESCE(json_extract((CASE WHEN json_valid(display_metadata) THEN display_metadata ELSE json_object() END), '$._queued_prompt'), 0) = 1";

fn retire_queued(tx: &Transaction<'_>, session: &str) -> rusqlite::Result<usize> {
    tx.prepare_cached(RETIRE_QUEUED)?.execute([session])
}

/// Lets a chat go on that ended, and takes it out of the archive. A chat that a person put there stays there.
pub(super) fn open_again(tx: &Transaction<'_>, part: &str) -> rusqlite::Result<()> {
    retire_queued(tx, part)?;
    mark_later_chats(tx, part)?;
    tx.prepare_cached("UPDATE sessions SET ended_at = NULL, end_reason = NULL WHERE id = ?")?
        .execute([part])?;
    let mut parts = earlier_parts(tx, part)?;
    parts.push(part.to_owned());
    let parts = Json::from_iter(parts.iter().map(|part| Json::from(part.as_str())));
    tx.prepare_cached(
        "WITH parts AS (SELECT value AS id FROM json_each(?))
         UPDATE sessions SET archived = 0, auto_archived = 0
         WHERE id IN parts AND archived != 0 AND NOT EXISTS (
             SELECT 1 FROM sessions WHERE id IN parts AND archived != 0 AND COALESCE(auto_archived, 0) = 0
         )",
    )?
    .execute([parts.as_str()])?;
    Ok(())
}

/// Adds one to a counter of the chat, and returns it. The first part has the counters for all parts.
pub(super) fn count(
    tx: &Transaction<'_>,
    chat: &SessionId,
    counter: &str,
) -> Result<i64, StoreError> {
    let number = tx
        .prepare_cached(&format!(
            "UPDATE sessions SET {counter} = {counter} + 1 WHERE id = ? RETURNING {counter}"
        ))?
        .query_row([chat.as_str()], |row| row.get(0))
        .optional()?;
    number.ok_or_else(|| StoreError::NoSession(chat.clone()))
}

fn add_usage(tx: &Transaction<'_>, session: &SessionId, usage: &TurnUsage) -> rusqlite::Result<()> {
    // The first answer says which model server the chat really uses.
    tx.prepare_cached(
        "UPDATE sessions SET model = :model, billing_provider = :provider, billing_base_url = :base_url,
             billing_mode = NULL
         WHERE id = :id AND COALESCE(api_call_count, 0) = 0
             AND (model IS NOT :model OR billing_provider IS NOT :provider)",
    )?
    .execute(named_params! {
        ":id": session.as_str(),
        ":model": usage.model,
        ":provider": usage.provider,
        ":base_url": usage.base_url,
    })?;
    tx.prepare_cached(ADD_USAGE)?.execute(named_params! {
        ":id": session.as_str(),
        ":input": usage.input,
        ":output": usage.output,
        ":cache_read": usage.cache_read,
        ":cache_write": usage.cache_write,
        ":reasoning": usage.reasoning,
        ":provider": usage.provider,
        ":base_url": usage.base_url,
        ":model": usage.model,
        ":calls": usage.calls,
    })?;
    Ok(())
}

/// The form in which Hermes writes the route of a new chat: the names in order, and no spaces. A route has no lists and
/// no objects in it.
fn sorted_and_dense(route: &JsonObject) -> String {
    let members: BTreeMap<_, _> = route.iter().collect();
    let members = members.into_iter();
    let members = members.map(|(name, value)| format!("{}:{value}", Json::from(name)));
    format!("{{{}}}", Vec::from_iter(members).join(","))
}

#[cfg(test)]
mod tests {
    use std::{fs, io::Write};

    use ferrmes_types::{NewSession, Source, Timestamp};
    use rusqlite::Connection;

    use super::*;
    use crate::{
        StoreOptions,
        testing::{Log, is_alone},
    };

    /// Hermes refuses such a file in `validate_local_lineage`.
    #[test]
    fn the_parts_of_a_chat_must_fit() {
        let home = tempfile::tempdir().unwrap();
        let path = home.path().join("state.db");
        let store = Store::open(&path, StoreOptions::default()).unwrap();
        let file = Connection::open(&path).unwrap();
        file.pragma_update(None, "foreign_keys", false).unwrap();
        let add = "INSERT INTO sessions (id, source, started_at, end_reason, parent_session_id, model_config)
             VALUES (?1, 'local', 1, ?2, ?3, json_object('_reset_from', ?3))";
        for (id, end, before) in [
            ("one", Some(RESET_END), None),
            ("two", Some(RESET_END), Some("one")),
            ("three", Some("cli_close"), Some("two")),
            ("open", None, None),
            ("after open", None, Some("open")),
            ("lost", Some(RESET_END), None),
            ("circle", Some(RESET_END), Some("ring")),
            ("ring", Some(RESET_END), Some("circle")),
        ] {
            file.execute(add, (id, end, before)).unwrap();
        }
        let reader = store.reader().unwrap();
        for (first, expected) in [
            ("one", Some(vec!["one", "two", "three"])),
            ("three", Some(vec!["three"])),
            ("nobody", Some(vec![])),
            ("open", None),
            ("lost", None),
            ("circle", None),
        ] {
            let first_id = SessionId::new(first).unwrap();
            let parts = reader.read_once(|conn| parts_on(conn, &first_id)).unwrap();
            let parts = parts.as_ref().map(|parts| {
                let ids = parts.iter().map(|part| part.id.as_str());
                ids.collect::<Vec<_>>()
            });
            assert_eq!(parts, expected, "{first}");
        }
    }

    /// `record_auxiliary_usage` in `persistence/sqlite/conversation/_store/usage.py` of Hermes: the questions beside the
    /// turns have a row of their own, and the counts of the chat hold only the turns.
    #[test]
    fn a_question_beside_the_turns_does_not_count_for_the_chat() {
        let home = tempfile::tempdir().unwrap();
        let path = home.path().join("state.db");
        let mut store = Store::open(&path, StoreOptions::default()).unwrap();
        let id = SessionId::new("chat").unwrap();
        let chat = NewSession::new(id.clone(), Source::new("telegram").unwrap());
        store.create_session(&chat).unwrap();
        let usage = |input| TurnUsage {
            model: "small".to_owned(),
            provider: "custom".to_owned(),
            base_url: "http://127.0.0.1/v1".to_owned(),
            calls: 1,
            input,
            output: 1,
            cache_read: 0,
            cache_write: 0,
            reasoning: 0,
        };
        store.add_usage(&id, &usage(100)).unwrap();
        for _ in 0..2 {
            store
                .add_task_usage(&id, "title_generation", &usage(7))
                .unwrap();
        }
        let file = Connection::open(&path).unwrap();
        let of_chat = file.query_row("SELECT input_tokens FROM sessions", [], |row| row.get(0));
        assert_eq!(of_chat, Ok(100));
        let rows =
            "SELECT task, api_call_count, input_tokens FROM session_model_usage WHERE task <> ''";
        let mut rows = file.prepare(rows).unwrap();
        let rows = rows.query_map([], |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?)));
        let rows: Vec<(String, u64, u64)> = rows.unwrap().map(Result::unwrap).collect();
        assert_eq!(rows, [("title_generation".to_owned(), 2, 14)]);
    }

    /// The parity rule. `lineage_owner` and `local_receipt` in `persistence/sqlite/authority/_local.py` of Hermes do not
    /// report the damage, and `get_session` does.
    #[test]
    fn a_look_at_the_parts_does_not_report_damage() {
        if !is_alone("sessions::local::tests::a_look_at_the_parts_does_not_report_damage") {
            return;
        }
        let home = tempfile::tempdir().unwrap();
        let path = home.path().join("state.db");
        let log = Log::start();
        let store = Store::open(&path, StoreOptions::default()).unwrap();
        fs::OpenOptions::new()
            .write(true)
            .open(&path)
            .unwrap()
            .write_all(&[0])
            .unwrap();
        let reader = store.reader().unwrap();
        let chat = SessionId::new("one").unwrap();
        let damaged = "file is not a database";
        assert_eq!(
            reader
                .read_once(|conn| parts_on(conn, &chat))
                .unwrap_err()
                .to_string(),
            damaged
        );
        assert_eq!(log.lines(), [""; 0]);
        assert_eq!(reader.session(&chat).unwrap_err().to_string(), damaged);
        assert_eq!(log.lines().len(), 1, "{:?}", log.lines());
    }

    #[test]
    fn opening_a_local_chat_reports_damage() {
        if !is_alone("sessions::local::tests::opening_a_local_chat_reports_damage") {
            return;
        }
        let home = tempfile::tempdir().unwrap();
        let path = home.path().join("state.db");
        let log = Log::start();
        let store = Store::open(&path, StoreOptions::default()).unwrap();
        fs::OpenOptions::new()
            .write(true)
            .open(&path)
            .unwrap()
            .write_all(&[0])
            .unwrap();
        let reader = store.reader().unwrap();
        let chat = SessionId::new("one").unwrap();
        let damaged = "file is not a database";
        assert_eq!(reader.open_local(&chat).unwrap_err().to_string(), damaged);
        assert_eq!(log.lines().len(), 1, "{:?}", log.lines());
    }

    fn opened(profile: &str) -> (tempfile::TempDir, Store) {
        let home = tempfile::tempdir().unwrap();
        let options = StoreOptions {
            profile: Some(profile.to_owned()),
            ..StoreOptions::default()
        };
        let store = Store::open(&home.path().join("state.db"), options).unwrap();
        (home, store)
    }

    fn question() -> TurnInput {
        TurnInput {
            admission: "admission-1".to_owned(),
            request: "request-1".to_owned(),
            person: "uid:1000".to_owned(),
            epoch: 1,
            payload: Json::from(serde_json::json!({"text": "Go on"})),
        }
    }

    fn add_parent(path: &std::path::Path, created: Option<&str>, profile: Option<&str>) {
        let file = Connection::open(path).unwrap();
        file.execute(
            "INSERT INTO sessions (id, source, created_source, profile_name, started_at, session_key)
             VALUES ('parent', 'local', ?1, ?2, 10, 'same')",
            (created, profile),
        )
        .unwrap();
    }

    fn child_fields(path: &std::path::Path) -> (Option<String>, Option<String>) {
        Connection::open(path)
            .unwrap()
            .query_row(
                "SELECT created_source, profile_name FROM sessions WHERE id = 'child'",
                [],
                |row| Ok((row.get(0)?, row.get(1)?)),
            )
            .unwrap()
    }

    fn reset(store: &mut Store) {
        let parent = SessionId::new("parent").unwrap();
        let next = NextPart {
            id: SessionId::new("child").unwrap(),
            source: "cli".to_owned(),
            cwd: None,
            model: None,
            started_at: Timestamp::from_secs_f64(20.0),
        };
        store.reset_local_session(&parent, &parent, &next).unwrap();
    }

    /// Point 7 of ferrmes-7th.28 and OWN-025: reset copies a known profile, but an unrelated file has no owner.
    #[test]
    fn a_new_start_after_a_closed_chat_keeps_a_known_profile_and_origin() {
        let (home, mut store) = opened("desk");
        let path = home.path().join("state.db");
        add_parent(&path, Some("unknown"), Some(""));
        reset(&mut store);
        assert_eq!(child_fields(&path), (Some("cli".to_owned()), None));

        let (home, mut store) = opened("desk");
        let path = home.path().join("state.db");
        add_parent(&path, Some("cli"), Some("ops"));
        reset(&mut store);
        assert_eq!(
            child_fields(&path),
            (Some("cli".to_owned()), Some("ops".to_owned()))
        );

        let (home, mut store) = opened("desk");
        let path = home.path().join("state.db");
        add_parent(&path, Some("gui"), None);
        reset(&mut store);
        assert_eq!(child_fields(&path), (Some("desktop".to_owned()), None));
    }

    /// Point 12 of ferrmes-7th.28. Continuing an ended chat marks later chats of that version and leaves the rest.
    #[test]
    fn an_ended_chat_that_goes_on_marks_only_later_chats_of_its_version() {
        let (home, mut store) = opened("desk");
        let path = home.path().join("state.db");
        let file = Connection::open(&path).unwrap();
        let add = "INSERT INTO sessions (id, source, started_at, end_reason, parent_session_id, session_key, model_config)
             VALUES (?1, ?2, ?3, ?4, ?5, 'same', ?6)";
        for row in [
            ("parent", "local", 10.0, Some("session_reset"), None, None),
            ("later", "local", 20.0, None, Some("parent"), None),
            ("older", "local", 5.0, None, Some("parent"), None),
            (
                "branch",
                "local",
                20.0,
                None,
                Some("parent"),
                Some("{\"_branched_from\":\"x\"}"),
            ),
            ("tool", "tool", 20.0, None, Some("parent"), None),
            (
                "kept",
                "local",
                20.0,
                None,
                Some("parent"),
                Some("{\"_reset_from\":\"already\"}"),
            ),
        ] {
            file.execute(add, row).unwrap();
        }
        drop(file);
        let parent = SessionId::new("parent").unwrap();
        store
            .start_turn(&parent, &parent, &question(), None)
            .unwrap();
        let file = Connection::open(&path).unwrap();
        let mark = |id: &str| {
            file.query_row(
                "SELECT json_extract(model_config, '$._reset_from') FROM sessions WHERE id = ?1",
                [id],
                |row| row.get::<_, Option<String>>(0),
            )
            .unwrap()
        };
        assert_eq!(mark("later").as_deref(), Some("parent"));
        assert_eq!(mark("older"), None);
        assert_eq!(mark("branch"), None);
        assert_eq!(mark("tool"), None);
        assert_eq!(mark("kept").as_deref(), Some("already"));
        let ended = file
            .query_row(
                "SELECT end_reason FROM sessions WHERE id = 'parent'",
                [],
                |row| row.get::<_, Option<String>>(0),
            )
            .unwrap();
        assert_eq!(ended, None);
    }

    /// Point 5 of ferrmes-7th.28. Hermes `int()` keeps the sign and drops only the fraction. An empty number is 0.
    #[test]
    fn token_numbers_below_zero_or_with_a_fraction_match_python_int() {
        let (home, store) = opened("desk");
        let path = home.path().join("state.db");
        Connection::open(&path)
            .unwrap()
            .execute(
                "INSERT INTO sessions (id, source, started_at, input_tokens, output_tokens, reasoning_tokens, api_call_count)
                 VALUES ('s', 'cli', 1, -3.9, 1.9, NULL, '')",
                [],
            )
            .unwrap();
        let found = store
            .reader()
            .unwrap()
            .session(&SessionId::new("s").unwrap())
            .unwrap()
            .unwrap();
        assert_eq!(found.usage.input, -3);
        assert_eq!(found.usage.output, 1);
        assert_eq!(found.usage.reasoning, 0);
        assert_eq!(found.usage.calls, 0);
    }

    /// Point 5 of ferrmes-7th.28. A token number outside `i64` is not a count. The largest `f64` the cast keeps still is.
    #[test]
    #[expect(
        clippy::cast_precision_loss,
        reason = "the bound is the same float the reader compares"
    )]
    fn a_token_number_outside_i64_is_zero_and_the_bound_is_kept() {
        let (home, store) = opened("desk");
        let path = home.path().join("state.db");
        let file = Connection::open(&path).unwrap();
        file.execute(
            "INSERT INTO sessions (id, source, started_at, input_tokens, output_tokens, reasoning_tokens, cache_read_tokens)
             VALUES ('wide', 'cli', 1, ?1, ?2, ?3, ?4)",
            (1e20_f64, -1e20_f64, i64::MAX as f64, i64::MIN as f64),
        )
        .unwrap();
        let found = store
            .reader()
            .unwrap()
            .session(&SessionId::new("wide").unwrap())
            .unwrap()
            .unwrap();
        assert_eq!(found.usage.input, 0);
        assert_eq!(found.usage.output, 0);
        assert_eq!(found.usage.reasoning, i64::MAX);
        assert_eq!(found.usage.cache_read, i64::MIN);
    }

    /// Point 4 of ferrmes-7th.28. A new local chat is in the file, and a stop that already began inserts nothing.
    #[test]
    fn a_new_local_chat_is_saved_unless_the_stop_began() {
        let (_home, mut store) = opened("desk");
        let chat = SessionId::new("local").unwrap();
        let session = NewSession::new(chat.clone(), Source::new("cli").unwrap());
        let added = store
            .create_local_session(&session, Timestamp::from_secs_f64(1.0), None, || false)
            .unwrap();
        assert!(added);
        let found = store.reader().unwrap().session(&chat).unwrap();
        assert!(found.is_some());
        let again = store
            .create_local_session(&session, Timestamp::from_secs_f64(2.0), None, || true)
            .unwrap();
        assert!(!again);
    }

    /// Point 12 of ferrmes-7th.28. A prompt accepted while the chat was busy, and never run, is hidden when the
    /// chat goes on. The row stays. A prompt that ran, and an answer, stay on screen.
    #[test]
    fn a_prompt_that_never_ran_is_hidden_when_the_chat_goes_on() {
        let (home, mut store) = opened("desk");
        let path = home.path().join("state.db");
        let file = Connection::open(&path).unwrap();
        file.execute(
            "INSERT INTO sessions (id, source, started_at, end_reason) VALUES ('parent', 'local', 1, 'idle')",
            [],
        )
        .unwrap();
        let add =
            "INSERT INTO messages (session_id, role, content, timestamp, display_metadata, active)
             VALUES ('parent', ?1, ?2, ?3, ?4, 1)";
        file.execute(add, ("user", "never ran", 1.0, r#"{"_queued_prompt":1}"#))
            .unwrap();
        file.execute(add, ("user", "asked", 2.0, None::<String>))
            .unwrap();
        file.execute(
            add,
            ("assistant", "queued answer", 3.0, r#"{"_queued_prompt":1}"#),
        )
        .unwrap();
        drop(file);
        let parent = SessionId::new("parent").unwrap();
        store
            .start_turn(&parent, &parent, &question(), None)
            .unwrap();
        let file = Connection::open(&path).unwrap();
        let active = |content: &str| {
            file.query_row(
                "SELECT active FROM messages WHERE content = ?1",
                [content],
                |row| row.get::<_, i64>(0),
            )
            .unwrap()
        };
        assert_eq!(active("never ran"), 0);
        assert_eq!(active("asked"), 1);
        assert_eq!(active("queued answer"), 1);
        let ended = file
            .query_row(
                "SELECT end_reason FROM sessions WHERE id = 'parent'",
                [],
                |row| row.get::<_, Option<String>>(0),
            )
            .unwrap();
        assert_eq!(ended, None);
    }

    /// A damaged setting stays when a later chat is marked. Hermes `json_set` fails and changes nothing.
    #[test]
    fn a_damaged_setting_stays_when_a_later_chat_is_marked() {
        let (home, mut store) = opened("desk");
        let path = home.path().join("state.db");
        Connection::open(&path)
            .unwrap()
            .execute_batch(
                "INSERT INTO sessions (id, source, started_at, end_reason, session_key)
                 VALUES ('parent', 'local', 1, 'session_reset', 'same');
                 INSERT INTO sessions (id, source, started_at, parent_session_id, session_key, model_config)
                 VALUES ('child', 'local', 2, 'parent', 'same', '{');
                ",
            )
            .unwrap();
        let parent = SessionId::new("parent").unwrap();
        let refused = store.start_turn(&parent, &parent, &question(), None);
        assert!(refused.is_err(), "{refused:?}");
        let kept = Connection::open(&path)
            .unwrap()
            .query_row(
                "SELECT model_config FROM sessions WHERE id = 'child'",
                [],
                |row| row.get::<_, String>(0),
            )
            .unwrap();
        assert_eq!(kept, "{");
    }

    /// `iso_local_in` writes naive local wall-clock time, not UTC.
    #[test]
    fn iso_local_in_writes_local_time_for_fixed_offsets() {
        let east = chrono::FixedOffset::east_opt(2 * 3600).unwrap();
        let west = chrono::FixedOffset::west_opt(5 * 3600).unwrap();
        // 2026-12-26T10:00:00.123456Z
        let ts = 1_798_279_200.123_456;
        assert_eq!(iso_local_in(ts, &east), "2026-12-26T12:00:00.123456");
        assert_eq!(iso_local_in(ts, &west), "2026-12-26T05:00:00.123456");
    }

    /// Resetting a local chat writes the fresh sorted entry and lineage that Hermes writes
    /// in `state_meta` and `gateway_routing`.
    #[test]
    fn a_reset_writes_the_hermes_state_meta_and_gateway_routing() {
        let fixture: serde_json::Value = serde_json::from_str(include_str!(
            "../../../../tests/gateway/hermes/receipt.json"
        ))
        .unwrap();
        let s1 = fixture["session_id"].as_str().unwrap();
        let route_key = fixture["route"].as_str().unwrap();
        let principal = fixture["principal_id"].as_str().unwrap();
        let create_meta = fixture["create_state_meta"].as_str().unwrap();
        let create_route = fixture["create_gateway_routing"].as_str().unwrap();
        let reset_ts = fixture["reset_timestamp"].as_str().unwrap();

        let (home, mut store) = opened("default");
        let mut session =
            NewSession::new(SessionId::new(s1).unwrap(), Source::new("local").unwrap());
        session.details.route = Route::local(&session.id, principal);
        let receipt = NewReceipt {
            receipt: create_meta,
            route: route_key,
            entry: create_route,
        };
        assert!(
            store
                .create_local_session(
                    &session,
                    Timestamp::from_secs_f64(1000.0),
                    Some(&receipt),
                    || false
                )
                .unwrap()
        );
        // Dirty token counters in gateway_routing to verify reset zeroes them.
        let path = home.path().join("state.db");
        Connection::open(&path)
            .unwrap()
            .execute(
                "UPDATE gateway_routing SET entry_json = json_set(entry_json, '$.input_tokens', 99) WHERE scope = '' AND session_key = ?1",
                [route_key],
            )
            .unwrap();

        let next = NextPart {
            id: SessionId::new("reset-child").unwrap(),
            source: "cli".to_owned(),
            cwd: Some("/".to_owned()),
            model: Some("small".to_owned()),
            started_at: Timestamp::from_secs_f64(1005.0),
        };
        store
            .reset_local_session(&session.id, &session.id, &next)
            .unwrap();

        let conn = Connection::open(&path).unwrap();
        let meta_raw: String = conn
            .query_row(
                "SELECT value FROM state_meta WHERE key = ?1",
                [format!("gateway.local_policy.v1:{s1}")],
                |row| row.get(0),
            )
            .unwrap();
        let route_raw: String = conn
            .query_row(
                "SELECT entry_json FROM gateway_routing WHERE scope = '' AND session_key = ?1",
                [route_key],
                |row| row.get(0),
            )
            .unwrap();
        let actual_ts = iso_local(1005.0);
        let normalized_meta = meta_raw.replace(&actual_ts, reset_ts);
        let normalized_route = route_raw.replace(&actual_ts, reset_ts);
        assert_eq!(
            normalized_meta,
            fixture["reset_state_meta"].as_str().unwrap()
        );
        assert_eq!(
            normalized_route,
            fixture["reset_gateway_routing"].as_str().unwrap()
        );
    }

    /// `Reader::open_local` reads parts, open record, and lineage in one read transaction so
    /// concurrent resets never produce a split snapshot.
    #[test]
    fn open_local_sees_one_consistent_snapshot_during_a_reset() {
        let fixture: serde_json::Value = serde_json::from_str(include_str!(
            "../../../../tests/gateway/hermes/receipt.json"
        ))
        .unwrap();
        let s1 = fixture["session_id"].as_str().unwrap().to_owned();
        let route_key = fixture["route"].as_str().unwrap();
        let principal = fixture["principal_id"].as_str().unwrap();
        let create_meta = fixture["create_state_meta"].as_str().unwrap();
        let create_route = fixture["create_gateway_routing"].as_str().unwrap();

        let (_home, mut store) = opened("default");
        let root = SessionId::new(&s1).unwrap();
        let mut session = NewSession::new(root.clone(), Source::new("local").unwrap());
        session.details.route = Route::local(&root, principal);
        let receipt = NewReceipt {
            receipt: create_meta,
            route: route_key,
            entry: create_route,
        };
        store
            .create_local_session(
                &session,
                Timestamp::from_secs_f64(1000.0),
                Some(&receipt),
                || false,
            )
            .unwrap();

        let reader = store.reader().unwrap();
        let done = std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false));
        let done_reader = std::sync::Arc::clone(&done);
        let root_reader = root.clone();
        let reader_thread = std::thread::spawn(move || {
            let mut reads = 0usize;
            while !done_reader.load(std::sync::atomic::Ordering::Relaxed) || reads < 5 {
                match reader.open_local(&root_reader).unwrap() {
                    LocalChat::Found {
                        parts,
                        receipt,
                        lineage,
                    } => {
                        assert_eq!(lineage, None, "unexpected lineage fault during reset");
                        let receipt: serde_json::Value =
                            serde_json::from_str(receipt.as_deref().unwrap()).unwrap();
                        let tip = receipt["entry"]["session_id"].as_str().unwrap();
                        assert_eq!(
                            parts.last().unwrap().id.as_str(),
                            tip,
                            "parts and receipt split across a reset"
                        );
                        reads += 1;
                    }
                    other => panic!("unexpected state during reset: {other:?}"),
                }
            }
            reads
        });

        let mut current = root.clone();
        for step in 1..=20 {
            let next_id = SessionId::new(format!("part-{step}")).unwrap();
            let next = NextPart {
                id: next_id.clone(),
                source: "cli".to_owned(),
                cwd: Some("/".to_owned()),
                model: Some("small".to_owned()),
                started_at: Timestamp::from_secs_f64(1000.0 + f64::from(step)),
            };
            store.reset_local_session(&root, &current, &next).unwrap();
            current = next_id;
        }
        done.store(true, std::sync::atomic::Ordering::Relaxed);
        let reads = reader_thread.join().unwrap();
        assert!(reads >= 5);
    }

    /// Every lineage refusal line matches the recorded Hermes v1.0.8 lines (`:22`, `:27`, `:34`).
    #[test]
    fn lineage_warning_matches_recorded_hermes_lines() {
        let fixture: serde_json::Value = serde_json::from_str(include_str!(
            "../../../../tests/gateway/hermes/receipt.json"
        ))
        .unwrap();
        let expected: serde_json::Value = serde_json::from_str(include_str!(
            "../../../../tests/gateway/hermes/receipt_refusals.json"
        ))
        .unwrap();
        let s1 = fixture["session_id"].as_str().unwrap();
        let (home, _store) = opened("default");
        let conn = Connection::open(home.path().join("state.db")).unwrap();
        conn.execute(
            "INSERT INTO sessions (id, source, started_at, end_reason) VALUES (?1, 'local', 1, 'session_reset')",
            [s1],
        )
        .unwrap();
        conn.execute(
            "INSERT INTO sessions (id, source, started_at, end_reason) VALUES ('other', 'local', 1, 'session_reset')",
            [],
        )
        .unwrap();
        conn.execute(
            "INSERT INTO sessions (id, parent_session_id, source, started_at, model_config) VALUES ('s3', 'other', 'local', 2, ?1)",
            [format!(r#"{{"_reset_from":"{s1}"}}"#)],
        )
        .unwrap();
        conn.execute(
            "INSERT INTO sessions (id, parent_session_id, source, started_at, model_config) VALUES ('s4', ?1, 'local', 2, '{}')",
            [s1],
        )
        .unwrap();

        let bad_shape = serde_json::json!({
            "session_id": s1,
            "entry": {"session_id": "s2"},
            "lineage": [s1],
        });
        assert_eq!(
            lineage_warning(&conn, &bad_shape.to_string()).unwrap(),
            expected["lineage_shape"].as_str()
        );
        let missing_child = serde_json::json!({
            "session_id": s1,
            "entry": {"session_id": "missing"},
            "lineage": [s1, "missing"],
        });
        assert_eq!(
            lineage_warning(&conn, &missing_child.to_string()).unwrap(),
            expected["lineage_missing_child"].as_str()
        );
        let wrong_parent = serde_json::json!({
            "session_id": s1,
            "entry": {"session_id": "s3"},
            "lineage": [s1, "s3"],
        });
        assert_eq!(
            lineage_warning(&conn, &wrong_parent.to_string()).unwrap(),
            expected["lineage_wrong_parent"].as_str()
        );
        let unmarked_reset = serde_json::json!({
            "session_id": s1,
            "entry": {"session_id": "s4"},
            "lineage": [s1, "s4"],
        });
        assert_eq!(
            lineage_warning(&conn, &unmarked_reset.to_string()).unwrap(),
            expected["lineage_unmarked_reset"].as_str()
        );
    }
}
