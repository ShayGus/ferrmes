//! The chats: who made them and with which settings, and what they used.

use std::time::{SystemTime, UNIX_EPOCH};

use chrono::{Local, NaiveDateTime};
use rusqlite::{Connection, OptionalExtension, Transaction, named_params, params};
use serde::Deserialize;
use serde_json::{Map, Value, json};

use super::{StoreError, meta, queue, set_meta};
use crate::gateway::{
    ids::{Generation, PrincipalId, Revision, SessionId},
    rpc::Refusal,
};

/// The value with this name says who made a chat and with which settings. Each chat of a client on this
/// computer has one.
const RECEIPT: &str = "gateway.local_policy.v1:";
/// The value with this name says that the chat was deleted. Its name is not free again.
const RETIRED: &str = "gateway.retired_session.v1.";
/// The client shows `local-` and 16 digits of a name.
const LENGTH_OF_SHORT_NAME: usize = 22;

/// A chat as it is in the file.
pub(in crate::gateway) struct StoredChat {
    pub(in crate::gateway) id: SessionId,
    pub(in crate::gateway) model: Option<String>,
    pub(in crate::gateway) generation: Generation,
    pub(in crate::gateway) revision: Revision,
    pub(in crate::gateway) pending: Vec<queue::Admission>,
}

/// The name of the place where the messages of a chat come from and go to.
pub(in crate::gateway) fn route_name(id: &SessionId) -> String {
    format!("agent:main:local:dm:{id}")
}

/// What the database keeps of a new chat: who made it, and with which settings.
#[derive(Debug, Deserialize)]
pub(in crate::gateway) struct NewChat {
    session_id: SessionId,
    principal_id: PrincipalId,
    route: String,
    entry: Value,
    policy: Value,
    #[serde(flatten)]
    others: Map<String, Value>,
}

/// Adds a chat. Returns whether it is new. The same request a second time gives the first chat.
///
/// `kind` is the kind of the command that made the chat. `profile` is the name of the profile.
pub(in crate::gateway) fn create(
    change: &Transaction<'_>,
    chat: &NewChat,
    kind: Option<&str>,
    profile: &str,
) -> Result<bool, Refusal> {
    let NewChat {
        session_id,
        principal_id,
        route,
        entry,
        policy,
        others,
    } = chat;
    let mut receipt = json!({
        "session_id": session_id, "principal_id": principal_id, "route": route, "entry": entry, "policy": policy,
    });
    for (name, value) in others {
        receipt[name] = value.clone();
    }
    let name = format!("{RECEIPT}{session_id}");
    if let Some(known) = meta(change, &name)? {
        let known: Value = serde_json::from_str(&known)?;
        let is_same = |name| known[name] == receipt[name];
        let is_the_same = ["profile_id", "principal_id", "request_id", "route"].map(is_same)
            == [true; 4]
            && request(&known["policy"])? == request(policy)?;
        return if is_the_same {
            Ok(false)
        } else {
            Err(Refusal::InvalidValues)
        };
    }
    if meta(change, &format!("{RETIRED}{session_id}"))?.is_some() {
        return Err(Refusal::NotFound);
    }
    let is_taken = change
        .prepare("SELECT 1 FROM gateway_routing WHERE scope = '' AND session_key = ?")?
        .exists([route])?;
    if is_taken {
        return Err(Refusal::Taken);
    }
    let request = request(policy)?;
    let folder = match request["row_cwd"].as_str() {
        None => policy["cwd"].as_str(),
        Some(folder) => Some(folder).filter(|folder| !folder.is_empty()),
    };
    let project = request["project_id"].as_str();
    let created_at = entry["created_at"].as_str().and_then(unix_time);
    let origin = &entry["origin"];
    change.execute(
        "INSERT INTO sessions (id, source, created_source, user_id, session_key, chat_id, chat_type, model,
             cwd, profile_name, origin_json, started_at, project_id)
         VALUES (:id, :source, :kind, :principal, :route, :chat, 'dm', :model, :cwd, :profile, :origin,
             :created_at, :project)",
        named_params! {
            ":id": session_id, ":source": policy["source"].as_str(), ":kind": kind, ":principal": principal_id,
            ":route": route, ":chat": origin["chat_id"].as_str(), ":model": policy["model"].as_str(),
            ":cwd": folder, ":profile": profile, ":origin": origin.to_string(), ":created_at": created_at,
            ":project": project.filter(|project| !project.trim().is_empty()),
        },
    )?;
    change.execute(
        "INSERT INTO gateway_routing VALUES ('', ?, ?, ?)",
        params![route, entry.to_string(), created_at],
    )?;
    set_meta(change, &name, &receipt.to_string())?;
    Ok(true)
}

/// What the client asked for when it made the chat.
fn request(policy: &Value) -> serde_json::Result<Value> {
    serde_json::from_str(policy["request_json"].as_str().unwrap_or("{}"))
}

/// The seconds from 1970 to a time of this computer without its zone.
fn unix_time(text: &str) -> Option<f64> {
    let time: NaiveDateTime = text.parse().ok()?;
    let time = time.and_local_timezone(Local).earliest()?;
    let since_1970 = SystemTime::from(time).duration_since(UNIX_EPOCH).ok()?;
    Some(since_1970.as_secs_f64())
}

/// Reads a chat.
pub(in crate::gateway) fn load(
    base: &Connection,
    id: &SessionId,
) -> Result<Option<StoredChat>, StoreError> {
    let Some((generation, revision)) = numbers(base, id)? else {
        return Ok(None);
    };
    // A chat of a chat app has no receipt.
    let receipt: Value = match meta(base, &format!("{RECEIPT}{id}"))? {
        Some(receipt) => serde_json::from_str(&receipt)?,
        None => Value::Null,
    };
    Ok(Some(StoredChat {
        id: id.clone(),
        model: receipt["policy"]["model"].as_str().map(str::to_owned),
        generation,
        revision,
        pending: queue::open_messages(base, id)?,
    }))
}

/// The chat that has the messages now. The agent makes a new one when it makes a long chat shorter.
pub(in crate::gateway) fn transcript(
    base: &Connection,
    id: &SessionId,
) -> Result<SessionId, StoreError> {
    let Some(receipt) = meta(base, &format!("{RECEIPT}{id}"))? else {
        return Ok(id.clone());
    };
    let receipt: Value = serde_json::from_str(&receipt)?;
    let last = receipt["lineage"]
        .as_array()
        .and_then(|lineage| lineage.last()?.as_str());
    Ok(last.map_or_else(|| id.clone(), |last| last.to_owned().into()))
}

/// The number of turns and the number of changes of a chat.
pub(in crate::gateway) fn numbers(
    base: &Connection,
    id: &SessionId,
) -> rusqlite::Result<Option<(Generation, Revision)>> {
    base.query_row(
        "SELECT runtime_generation, runtime_revision FROM sessions WHERE id = ?",
        [id],
        |row| Ok((row.get(0)?, row.get(1)?)),
    )
    .optional()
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
    if is_known(name)? || !name.as_str().starts_with("local-") && numbers(base, name)?.is_some() {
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
