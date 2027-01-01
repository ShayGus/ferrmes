//! What `state.db` keeps for the API server: the route of each of its chats, the key that a program declared for a
//! chat, the settings of the last request, and the saved result of a request.
//!
//! The rules are those of `persistence/sqlite/authority/_binding_api.py`, `_runtime_retirement.py`, `_admission_owner.py`,
//! `persistence/sqlite/conversation/_store/terminal.py` and `session_rules/api_payloads.py` of Hermes (MIT, see
//! `test-kit/HERMES-LICENSE`).

use std::collections::HashSet;

use ferrmes_types::{Json, JsonObject, SessionId, Wtf8, Wtf8Buf};
use rusqlite::{Connection, OptionalExtension as _, Transaction};
use sha2::{Digest as _, Sha256};
use tracing::warn;

use super::{
    RETIRED_PREFIX, compression,
    local::WAIT,
    turns::{
        ADMISSION_PREFIX, AdmissionError, AdmissionRow, NewAdmission, RESULT_PREFIX, admission_row,
        canonical, check_epoch, for_cell, load_admission_or_tombstone, terminal_identity_key,
        tombstone,
    },
};
use crate::{Reader, Store, StoreError, schema::meta};

/// The person of every request of the API server.
pub const API_PRINCIPAL: &str = "api";

pub(super) const BINDING_PREFIX: &str = "gateway.api.binding.v1.";
pub(super) const DECLARED_PREFIX: &str = "gateway.api.conversation.v1.";
pub(super) const SETTINGS_PREFIX: &str = "gateway.api.settings.v1.";
/// Marks a saved result whose answer is there one time only.
const STORED: &str = "_stored";

/// The rows of ended requests that still have pictures, sound or the history that a program sent.
/// Hermes: `_CANDIDATES`.
const TOO_LARGE: &str = "SELECT admission_id FROM session_admissions
    WHERE status = 'terminal' AND principal_id = 'api'
      AND ((json_type(payload_json, '$.api_turn_v1.media') IS NOT NULL AND payload_json LIKE '%data:image/%')
        OR (json_type(payload_json, '$.api_turn_v1.history') = 'array' AND request_id NOT LIKE 'responses:%')
        OR (json_type(payload_json, '$.api_turn_v1') IS NOT NULL AND payload_json LIKE '%\"input_audio\"%'))";

/// What an API request adds to its admission.
#[derive(Clone, Copy, Debug)]
pub struct ApiTarget<'a> {
    /// The settings of the request, which a later turn of the chat without a request uses.
    pub settings: &'a Json,
    /// Whether the program gave the request its name. Only such a name can be one of a deleted chat.
    pub has_client_key: bool,
}

/// A chat that the API server takes. Hermes: `NewApiBinding`.
#[derive(Clone, Copy, Debug)]
pub struct NewApiBinding<'a> {
    pub epoch: i64,
    pub session: &'a SessionId,
    pub route: &'a str,
    /// The place of the chat, in the form of the routing table.
    pub origin: &'a Json,
    pub entry: &'a Json,
    pub receipt: &'a JsonObject,
    /// The key that the program declared for the chat.
    pub declared_key: Option<&'a str>,
    /// The key of the caller, which an earlier Hermes wrote on the row of the chat.
    pub caller_key: Option<&'a str>,
    /// The name of the chain, if the walk over deleted chats found this one.
    pub walked_from: Option<&'a str>,
    /// Seconds from 1970.
    pub now: f64,
}

/// The chat with this place in its chain: the name itself, then `api-` with a part of the digest.
/// Hermes: `api_generation_id`.
#[must_use]
pub fn api_generation_id(session: &str, generation: u64) -> String {
    if generation == 0 {
        return session.to_owned();
    }
    let digest = Sha256::digest(format!("{session}\0{generation}"));
    let digest = base16ct::lower::encode_string(&digest);
    format!("api-{}", &digest[..16])
}

/// One request name belongs to one chat, also when that chat was deleted. Hermes: `_admit_target` and `_one_target`.
pub(super) fn admit_target(
    tx: &Transaction<'_>,
    input: NewAdmission<'_>,
    target: ApiTarget<'_>,
) -> Result<Result<(), AdmissionError>, StoreError> {
    let refused = || {
        Ok(Err(AdmissionError::Conflict {
            field: None,
            detail: None,
        }))
    };
    let is_elsewhere = tx
        .prepare_cached(
            "SELECT 1 FROM session_admissions
             WHERE principal_id = 'api' AND request_id = ? AND target_session_id != ?",
        )?
        .exists((input.request_id, input.session_id.as_str()))?;
    if is_elsewhere {
        return refused();
    }
    if target.has_client_key {
        let mut retired = retired_api_admissions(tx, input.request_id)?.into_iter();
        if retired.any(|row| row.target_session_id != input.session_id.as_str()) {
            return refused();
        }
    }
    meta::set(
        tx,
        &format!("{SETTINGS_PREFIX}{}", input.session_id),
        &for_cell(&canonical(target.settings)),
    )?;
    Ok(Ok(()))
}

/// The ended requests of deleted chats with this name.
fn retired_api_admissions(
    conn: &Connection,
    request: &str,
) -> Result<Vec<AdmissionRow>, StoreError> {
    let mut query = conn.prepare_cached(
        "SELECT value FROM state_meta WHERE key GLOB ?
           AND json_extract(value, '$.principal_id') = 'api' AND json_extract(value, '$.request_id') = ?",
    )?;
    let rows = query.query_map((format!("{ADMISSION_PREFIX}*"), request), |row| {
        row.get::<_, String>(0)
    })?;
    let mut found = Vec::new();
    for row in rows {
        if let Some((_, row)) = tombstone(&row?, "")? {
            found.push(row);
        }
    }
    Ok(found)
}

/// Writes the result of an ended request. The answer is there one time: the last message of the assistant gets `null` when
/// it has the same text. Hermes: `_store_result` and `encode_result`.
pub(super) fn save_result(
    tx: &Transaction<'_>,
    admission: &str,
    result: &Json,
) -> rusqlite::Result<()> {
    let encoded = encode(result);
    let encoded = encoded.as_ref().unwrap_or(result);
    meta::set(
        tx,
        &format!("{RESULT_PREFIX}{admission}"),
        &for_cell(&canonical(encoded)),
    )
}

/// Takes the history and the thoughts out of a saved result. The answer stays. Hermes: `_compact_result`.
pub(super) fn shorten_result(tx: &Transaction<'_>, admission: &str) -> Result<(), StoreError> {
    let Some(saved) = note(tx, &format!("{RESULT_PREFIX}{admission}"))? else {
        return Ok(());
    };
    let mut saved = decode(saved);
    if let Some(mut all) = saved.to_object()
        && let Some(mut result) = all.get("result").and_then(Json::to_object)
    {
        for name in ["last_reasoning", "tools", "_turn_user_row"] {
            result.remove(name);
        }
        result.insert("messages", Vec::<Json>::new().iter().collect());
        all.insert("result", Json::from(&result));
        saved = Json::from(&all);
    }
    Ok(save_result(tx, admission, &saved)?)
}

fn mark(name: &str, value: Json) -> Json {
    Json::from(&JsonObject::from_iter([
        ("v".into(), Json::from(1)),
        (name.into(), value),
    ]))
}

fn has_role(message: &Json, role: &str) -> bool {
    let said = message.get("role").and_then(|role| role.to_text());
    said.is_some_and(|said| *said == *Wtf8::new(role))
}

/// `None` if the result stays as it is.
fn encode(result: &Json) -> Option<Json> {
    let mut all = result.to_object()?;
    if let Some(raw) = all.get(STORED).cloned() {
        all.insert(STORED, mark("raw", raw));
        return Some(Json::from(&all));
    }
    let mut value = all.get("result")?.to_object()?;
    let mut messages = value.get("messages")?.to_items()?;
    let answer = value.get("final_response")?.to_text()?;
    let last = messages
        .iter()
        .rposition(|message| has_role(message, "assistant"))?;
    let mut message = messages[last].to_object()?;
    if answer.is_empty() || message.get("content")?.to_text()? != answer {
        return None;
    }
    message.insert("content", Json::from(serde_json::Value::Null));
    messages[last] = Json::from(&message);
    value.insert("messages", messages.iter().collect());
    all.insert("result", Json::from(&value));
    let place = i64::try_from(last).ok()?;
    all.insert(STORED, mark("reply_ref", Json::from(place)));
    Some(Json::from(&all))
}

/// The result as it was. A row without the exact mark of [`encode`] stays as it is. Hermes: `load_result`.
fn decode(saved: Json) -> Json {
    decoded(&saved).unwrap_or(saved)
}

fn decoded(saved: &Json) -> Option<Json> {
    let mut all = saved.to_object()?;
    let mark = all.get(STORED)?.to_object()?;
    if mark.iter().count() != 2 || mark.get("v")?.as_str() != "1" {
        return None;
    }
    if let Some(raw) = mark.get("raw") {
        all.insert(STORED, raw.clone());
        return Some(Json::from(&all));
    }
    let place = usize::try_from(mark.get("reply_ref")?.to_i64()?).ok()?;
    let mut value = all.get("result")?.to_object()?;
    let mut messages = value.get("messages")?.to_items()?;
    let answer = value.get("final_response")?.clone();
    answer.to_text()?;
    let mut message = messages.get(place)?.to_object()?;
    if !has_role(&messages[place], "assistant") || !message.get("content")?.is_null() {
        return None;
    }
    message.insert("content", answer);
    messages[place] = Json::from(&message);
    value.insert("messages", messages.iter().collect());
    all.insert("result", Json::from(&value));
    all.remove(STORED);
    Some(Json::from(&all))
}

/// A parsed note, as Python reads it.
fn note(conn: &Connection, key: &str) -> Result<Option<Json>, StoreError> {
    let text = meta::get(conn, key)?;
    Ok(text.map(|text| Json::parse(&text)).transpose()?)
}

fn text_in(object: &JsonObject, name: &str) -> Option<Wtf8Buf> {
    object.get(name).and_then(Json::to_text)
}

/// Whether the walk over the deleted chats of a chain is still right. A chat that the walk passed stays deleted from now
/// on, because its follower has the conversation. Hermes: `keep_passed_fences`.
fn keep_passed_chats(tx: &Transaction<'_>, chain: &str, session: &str) -> Result<bool, StoreError> {
    for generation in 0.. {
        let passed = api_generation_id(chain, generation);
        if passed == session {
            break;
        }
        let key = format!("{RETIRED_PREFIX}{passed}");
        if !meta::has(tx, &key)? {
            return Ok(false);
        }
        tx.prepare_cached(
            "UPDATE state_meta SET value = json_remove(value, '$.expires') WHERE key = ? AND json_valid(value)",
        )?
        .execute([key])?;
    }
    Ok(true)
}

/// Gives a declared key to a chat. Returns whether the chat has it now.
fn declare(tx: &Transaction<'_>, key: &str, session: &str) -> rusqlite::Result<bool> {
    let key = format!("{DECLARED_PREFIX}{key}");
    if let Some(holder) = meta::get(tx, &key)? {
        return Ok(holder == session);
    }
    meta::set_if_missing(tx, &key, session)?;
    Ok(true)
}

impl Store {
    /// Takes a chat for the API server: its row, its route and its receipt, in one write. A chat that has a receipt stays
    /// as it is. Hermes: `bind_api`.
    ///
    /// # Errors
    ///
    /// [`AdmissionError::NotFound`] for a deleted chat, [`AdmissionError::ChainMoved`] if a chat that the walk passed is
    /// back, [`AdmissionError::PermissionDenied`] for a chat of another program, [`AdmissionError::Conflict`] if another
    /// chat has the key or the route, or if the file does not work.
    pub fn bind_api(&mut self, binding: &NewApiBinding<'_>) -> Result<(), AdmissionError> {
        self.write_for(WAIT, |tx| {
            if let Err(stale) = check_epoch(tx, binding.epoch) {
                return Ok(Err(stale));
            }
            bind(tx, binding)
        })?
    }

    /// Takes the pictures, the sound and the history out of ended requests, because nobody reads them any more. `shorten`
    /// gets the saved request and its name, and gives the shorter one. Returns how many became shorter.
    /// Hermes: `compact_api_payloads`.
    ///
    /// # Errors
    ///
    /// If the file does not work.
    pub fn compact_api_payloads(
        &mut self,
        admissions: &[String],
        shorten: impl Fn(&Json, &str) -> Option<Json>,
    ) -> Result<usize, StoreError> {
        if admissions.is_empty() {
            return Ok(0);
        }
        let query = TOO_LARGE.replacen("admission_id", "payload_json, request_id", 1)
            + " AND admission_id = ?";
        self.write_for(WAIT, |tx| {
            let mut changed = 0;
            for admission in admissions {
                let row = tx
                    .prepare_cached(&query)?
                    .query_row([admission], |row| {
                        Ok((row.get::<_, String>(0)?, row.get::<_, String>(1)?))
                    })
                    .optional()?;
                let Some((payload, request)) = row else {
                    continue;
                };
                let Some(small) = shorten(&Json::parse(&payload)?, &request) else {
                    continue;
                };
                changed += tx
                    .prepare_cached(
                        "UPDATE session_admissions SET payload_json = ? WHERE admission_id = ?",
                    )?
                    .execute((for_cell(&canonical(&small)), admission))?;
            }
            Ok(changed)
        })
    }
}

fn bind(
    tx: &Transaction<'_>,
    binding: &NewApiBinding<'_>,
) -> Result<Result<(), AdmissionError>, StoreError> {
    const CONFLICT: AdmissionError = AdmissionError::Conflict {
        field: None,
        detail: None,
    };
    let (session, route) = (binding.session.as_str(), binding.route);
    if meta::has(tx, &format!("{RETIRED_PREFIX}{session}"))? {
        return Ok(Err(AdmissionError::NotFound));
    }
    if let Some(chain) = binding.walked_from.filter(|chain| !chain.is_empty())
        && !keep_passed_chats(tx, chain, session)?
    {
        return Ok(Err(AdmissionError::ChainMoved));
    }
    let key = format!("{BINDING_PREFIX}{session}");
    let declared_key = binding.declared_key.filter(|key| !key.is_empty());
    if let Some(saved) = note(tx, &key)? {
        let saved = saved.to_object().unwrap_or_default();
        let is_of_api = text_in(&saved, "storage_source")
            .is_none_or(|source| *source == *Wtf8::new("api_server"));
        if !is_of_api {
            return Ok(Err(AdmissionError::PermissionDenied));
        }
        let has_key = |key: &str| {
            text_in(&saved, "declared_key").is_some_and(|saved| *saved == *Wtf8::new(key))
        };
        return Ok(if declared_key.is_some_and(|key| !has_key(key)) {
            Err(CONFLICT)
        } else {
            Ok(())
        });
    }
    if let Some(key) = declared_key
        && !declare(tx, key, session)?
    {
        return Ok(Err(CONFLICT));
    }
    let row: Option<(Option<String>, Option<String>)> = tx
        .prepare_cached("SELECT source, session_key FROM sessions WHERE id = ?")?
        .query_row([session], |row| Ok((row.get(0)?, row.get(1)?)))
        .optional()?;
    let mut receipt = binding.receipt.clone();
    if let Some((source, saved_key)) = row {
        if source.as_deref() != Some("api_server") {
            return Ok(Err(AdmissionError::PermissionDenied));
        }
        // An earlier Hermes wrote the key of the caller on the row itself. The same caller takes the chat with it.
        if let Some(saved_key) = saved_key.filter(|key| !key.is_empty() && key != route) {
            let caller_key = binding.caller_key.filter(|key| !key.is_empty());
            if declared_key.or(caller_key) != Some(&saved_key) || !declare(tx, &saved_key, session)?
            {
                return Ok(Err(CONFLICT));
            }
            receipt.insert("declared_key", Json::from(saved_key.as_str()));
        }
    }
    let held: Option<String> = tx
        .prepare_cached(
            "SELECT json_extract(entry_json, '$.session_id') FROM gateway_routing
             WHERE scope = '' AND session_key = ?",
        )?
        .query_row([route], |row| row.get(0))
        .optional()?
        .flatten();
    if let Some(holder) = held.filter(|holder| holder != session) {
        // Only the repair of a stale route gives the route to another chat, and that one has no receipt.
        if meta::has(tx, &format!("{BINDING_PREFIX}{holder}"))? {
            return Ok(Err(CONFLICT));
        }
        warn!(
            target: "gateway.session_api",
            "API route of {session} taken back from heal replacement {holder}"
        );
    }
    let origin = for_cell(&canonical(binding.origin));
    let person = binding.origin.get("user_id").and_then(|id| id.to_text());
    let person = person.and_then(|id| id.into_string().ok());
    tx.prepare_cached(
        "INSERT INTO sessions (id, source, title, hidden, started_at) VALUES (?, 'api_server', NULL, 0, ?)
         ON CONFLICT(id) DO NOTHING",
    )?
    .execute((session, binding.now))?;
    tx.prepare_cached(
        "UPDATE sessions SET session_key = ?, chat_id = ?, user_id = ?, chat_type = 'dm', origin_json = ?
         WHERE id = ?",
    )?
    .execute((route, session, person, origin, session))?;
    tx.prepare_cached(
        "INSERT INTO gateway_routing (scope, session_key, entry_json, updated_at) VALUES ('', ?, ?, ?)
         ON CONFLICT(scope, session_key) DO UPDATE SET entry_json = excluded.entry_json",
    )?
    .execute((route, for_cell(&canonical(binding.entry)), binding.now))?;
    meta::set(tx, &key, &for_cell(&canonical(&Json::from(&receipt))))?;
    Ok(Ok(()))
}

impl Reader {
    /// The receipt of a chat that the API server took. Hermes: `api_binding_receipt`.
    ///
    /// # Errors
    ///
    /// If the file does not work.
    pub fn api_binding(&self, session: &SessionId) -> Result<Option<JsonObject>, StoreError> {
        self.read(|conn| {
            let receipt = note(conn, &format!("{BINDING_PREFIX}{session}"))?;
            Ok(receipt.and_then(|receipt| receipt.to_object()))
        })
    }

    /// The chat with the key that a program declared. An earlier Hermes wrote the key on the row of the chat.
    /// Hermes: `declared_session`, with the lookup in `sessions.session_key` after it.
    ///
    /// # Errors
    ///
    /// If the file does not work.
    pub fn declared_session(&self, key: &str) -> Result<Option<String>, StoreError> {
        self.read(|conn| {
            if let Some(session) = meta::get(conn, &format!("{DECLARED_PREFIX}{key}"))?
                && !session.is_empty()
            {
                return Ok(Some(session));
            }
            // An earlier Hermes had the key on the row of the chat.
            Ok(conn
                .prepare_cached(include_str!("newest_of_key.sql"))?
                .query_row([key, "api_server"], |row| row.get(0))
                .optional()?)
        })
    }

    /// The part of a chat that a program goes on in: the last part, and from there the deepest chat below it that has
    /// messages and is no fork. Hermes: `resolve_resume_session_id`.
    ///
    /// # Errors
    ///
    /// If the file does not work.
    pub fn resume_target(&self, session: &SessionId) -> Result<SessionId, StoreError> {
        /// How many chats the search goes down.
        const DEEPEST: usize = 32;
        self.read(|conn| {
            let tip = compression::tip(conn, session)?;
            let (mut current, mut deepest) = (tip.as_str().to_owned(), None);
            let mut seen = HashSet::from([current.clone()]);
            for _ in 0..DEEPEST {
                let has_messages = conn
                    .prepare_cached("SELECT 1 FROM messages WHERE session_id = ? LIMIT 1")?
                    .exists([&current])?;
                if has_messages {
                    deepest = Some(current.clone());
                }
                let child: Option<String> = conn
                    .prepare_cached(include_str!("resume_child.sql"))?
                    .query_row([&current], |row| row.get(0))
                    .optional()?;
                match child {
                    Some(child) if !child.is_empty() && seen.insert(child.clone()) => {
                        current = child;
                    }
                    _ => break,
                }
            }
            Ok(deepest
                .and_then(|deepest| SessionId::new(deepest).ok())
                .unwrap_or(tip))
        })
    }

    /// The first chat of a chain that nobody deleted. A request that is there again stays at its own chat, also when that
    /// one was deleted. Hermes: `first_generation`.
    ///
    /// # Errors
    ///
    /// If the file does not work.
    pub fn first_api_generation(
        &self,
        chain: &str,
        request: Option<&str>,
    ) -> Result<String, StoreError> {
        self.read(|conn| {
            for generation in 0.. {
                let id = api_generation_id(chain, generation);
                if !meta::has(conn, &format!("{RETIRED_PREFIX}{id}"))? {
                    return Ok(id);
                }
                let Some(request) = request else { continue };
                let Ok(session) = SessionId::new(id.as_str()) else {
                    continue;
                };
                if meta::has(
                    conn,
                    &terminal_identity_key(API_PRINCIPAL, session.as_str(), request),
                )? {
                    return Ok(id);
                }
            }
            Ok(chain.to_owned())
        })
    }

    /// Whether somebody deleted the chat with this name. Hermes: `retired_session`.
    ///
    /// # Errors
    ///
    /// If the file does not work.
    pub fn is_retired(&self, session: &SessionId) -> Result<bool, StoreError> {
        self.read(|conn| Ok(meta::has(conn, &format!("{RETIRED_PREFIX}{session}"))?))
    }

    /// Those of the admissions that ended, also if somebody deleted their chats. Hermes: `terminal_ids`.
    ///
    /// # Errors
    ///
    /// If the file does not work.
    pub fn terminal_admissions(&self, ids: &[String]) -> Result<Vec<String>, StoreError> {
        self.read(|conn| {
            let mut live = conn.prepare_cached(
                "SELECT 1 FROM session_admissions WHERE status = 'terminal' AND admission_id = ?",
            )?;
            let mut ended = Vec::new();
            for id in ids {
                if live.exists([id])? || meta::has(conn, &format!("{ADMISSION_PREFIX}{id}"))? {
                    ended.push(id.clone());
                }
            }
            Ok(ended)
        })
    }

    /// The requests of the API server with this name, in the order of their arrival, and then those of deleted chats.
    /// Hermes: `match_admissions`.
    ///
    /// # Errors
    ///
    /// If the file does not work.
    pub fn api_admissions(&self, request: &str) -> Result<Vec<AdmissionRow>, StoreError> {
        self.read(|conn| {
            let mut rows = live_api_admissions(conn, "request_id", request)?;
            rows.extend(retired_api_admissions(conn, request)?);
            Ok(rows)
        })
    }

    /// As [`Self::api_admissions`], without those of deleted chats.
    ///
    /// # Errors
    ///
    /// If the file does not work.
    pub fn live_api_admissions(&self, request: &str) -> Result<Vec<AdmissionRow>, StoreError> {
        self.read(|conn| live_api_admissions(conn, "request_id", request))
    }

    /// The request of the API server with this id, if its chat is not deleted.
    ///
    /// # Errors
    ///
    /// If the file does not work.
    pub fn live_api_admission(&self, id: &str) -> Result<Option<AdmissionRow>, StoreError> {
        self.read(|conn| Ok(live_api_admissions(conn, "admission_id", id)?.pop()))
    }

    /// The saved result of an ended request. `None` if it runs, waits, or has no saved result.
    /// Hermes: `admission_result`.
    ///
    /// # Errors
    ///
    /// If the file does not work.
    pub fn admission_result(&self, admission: &str) -> Result<Option<Json>, StoreError> {
        self.read(|conn| {
            let row = load_admission_or_tombstone(conn, admission)?;
            if row.is_none_or(|row| row.status != super::turns::AdmissionStatus::Terminal) {
                return Ok(None);
            }
            Ok(note(conn, &format!("{RESULT_PREFIX}{admission}"))?.map(decode))
        })
    }

    /// The settings of the last request of a chat.
    ///
    /// # Errors
    ///
    /// If the file does not work.
    pub fn api_settings(&self, session: &SessionId) -> Result<Option<JsonObject>, StoreError> {
        self.read(|conn| {
            let settings = note(conn, &format!("{SETTINGS_PREFIX}{session}"))?;
            Ok(settings.and_then(|settings| settings.to_object()))
        })
    }

    /// The ended requests that [`Store::compact_api_payloads`] can make shorter.
    ///
    /// # Errors
    ///
    /// If the file does not work.
    pub fn large_api_admissions(&self) -> Result<Vec<String>, StoreError> {
        self.read(|conn| {
            let mut query = conn.prepare_cached(TOO_LARGE)?;
            let rows = query.query_map([], |row| row.get(0))?;
            Ok(rows.collect::<rusqlite::Result<_>>()?)
        })
    }
}

/// The requests of the API server with this value in `column`, in the order of their arrival.
fn live_api_admissions(
    conn: &Connection,
    column: &str,
    value: &str,
) -> Result<Vec<AdmissionRow>, StoreError> {
    let mut query = conn.prepare_cached(&format!(
        "SELECT seq, admission_id, request_id, principal_id, target_session_id,
                payload_json, intent, status, outcome, owner_epoch, generation, transcript_mark
         FROM session_admissions WHERE principal_id = 'api' AND {column} = ? ORDER BY seq"
    ))?;
    let rows = query.query_map([value], |row| Ok(admission_row(row)))?;
    rows.map(|row| row?).collect()
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    fn json(value: serde_json::Value) -> Json {
        Json::from(value)
    }

    /// The cases of `tests/hermes_state/test_admission_result_codec.py` in Hermes.
    #[test]
    fn a_saved_result_has_its_answer_one_time() {
        let whole = json(json!({"result": {"final_response": "Hi", "messages": [
            {"role": "assistant", "content": "Hi"}, {"role": "tool", "content": "x"},
        ]}, "usage": {}}));
        let short = encode(&whole).unwrap();
        assert_eq!(
            serde_json::from_str::<serde_json::Value>(short.as_str()).unwrap(),
            json!({"result": {"final_response": "Hi", "messages": [
                {"role": "assistant", "content": null}, {"role": "tool", "content": "x"},
            ]}, "usage": {}, "_stored": {"v": 1, "reply_ref": 0}})
        );
        assert_eq!(decode(short), whole);

        let other = json(json!({"result": {"final_response": "Hi", "messages": [
            {"role": "assistant", "content": "Bye"},
        ]}}));
        assert_eq!(encode(&other), None);
        let has_mark = json(json!({"_stored": {"v": 1}, "result": 3}));
        assert_eq!(decode(encode(&has_mark).unwrap()), has_mark);
        let strange =
            json(json!({"_stored": {"v": 1, "reply_ref": 7}, "result": {"messages": []}}));
        assert_eq!(decode(strange.clone()), strange);
    }

    #[test]
    fn a_chain_of_chats_has_the_names_of_hermes() {
        assert_eq!(api_generation_id("api-1", 0), "api-1");
        // printf 'api-1\0001' | sha256sum
        let digest = base16ct::lower::encode_string(&Sha256::digest("api-1\u{0}1"));
        assert_eq!(
            api_generation_id("api-1", 1),
            format!("api-{}", &digest[..16])
        );
    }
}
