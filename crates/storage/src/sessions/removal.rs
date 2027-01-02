//! Deletes a chat with everything that the file has of it. A note stays for each of its rows and requests: a program
//! that sends the same request again gets the same answer, and nothing makes the chat a second time.
//!
//! The rules and the statements are those of `_store/retirement.py`, `_store/local.py`, `_store/media.py` and
//! `_store/sessions.py` in `persistence/sqlite/conversation` of Hermes (MIT, see `test-kit/HERMES-LICENSE`).

use std::{
    collections::{BTreeSet, HashSet},
    path::Path,
};

use ferrmes_types::{Json, JsonObject, SessionId, Timestamp};
use rusqlite::{Connection, Transaction};
use sha2::{Digest as _, Sha256};

use super::{
    RETIRED_PREFIX,
    agent::CLOSE_PREFIX,
    api::{BINDING_PREFIX, DECLARED_PREFIX, SETTINGS_PREFIX, shorten_result},
    delete_unused_prompts,
    leases::is_busy,
    permissions::PROMPTS_PREFIX,
    restarts::parts_of_chat,
    turns::{
        ADMISSION_PREFIX, QUEUE_HOLD_PREFIX, canonical, collect_hosted_document_paths, fingerprint,
        for_cell, terminal_identity_key,
    },
};
use crate::{
    Reader, Store, StoreError,
    messages::{
        archives::{NAMES_AN_ARCHIVE, archives_in},
        cells::Row,
    },
    schema::{
        marks::{DELEGATE_FROM, mark},
        meta,
    },
};

/// In `state_meta`, before the digest of the path of a file that came with a request of a deleted chat.
const MEDIA_PREFIX: &str = "gateway.media.retired.v1.";
/// The same for a file with a long output.
const ARCHIVE_PREFIX: &str = "gateway.spillover.retired.v1.";
const WORKER_PREFIX: &str = "gateway.terminal_worker.v1.";

/// Why a chat stays.
#[derive(Debug, thiserror::Error)]
pub enum NoRemoval {
    #[error("session '{0}' (or a delegate child) has an active turn lease or compression lock")]
    InUse(SessionId),
    /// It has a request that did not end.
    #[error("session_busy")]
    Busy,
    /// Nobody knows how a request of it ended.
    #[error("unknown_execution")]
    Unknown,
    #[error("{0}")]
    Store(#[from] StoreError),
}

/// A file that only deleted chats can have needed, with its note in `state_meta`.
#[derive(Clone, Debug)]
pub struct LeftFile {
    pub key: String,
    /// For a long output, its name. For a file of a request, an object with its path.
    pub value: Json,
}

impl Store {
    /// Deletes a chat with its helpers. The branches of it stay. Returns the ids of the deleted rows, the one of the chat
    /// first, or nothing if there is no such chat. `media_root` is the folder with the files of the requests.
    ///
    /// # Errors
    ///
    /// If a program works on the chat, or if the file does not work.
    pub fn delete_chat(
        &mut self,
        session: &SessionId,
        media_root: &str,
    ) -> Result<Vec<String>, NoRemoval> {
        let mut refusal = None;
        let removed = self.write(|tx| {
            refusal = None;
            let exists = tx
                .prepare_cached("SELECT 1 FROM sessions WHERE id = ?")?
                .exists([session.as_str()])?;
            if !exists {
                return Ok(Vec::new());
            }
            let mut rows = vec![session.to_string()];
            for part in parts_of_chat(tx, session.as_str())? {
                if !rows.contains(&part) {
                    rows.push(part);
                }
            }
            let helpers = helpers_of(tx, &rows)?;
            let mut is_in_use = false;
            for id in rows.iter().chain(&helpers) {
                is_in_use |= is_busy(tx, id)?;
            }
            if is_in_use {
                refusal = Some(NoRemoval::InUse(session.clone()));
                return Ok(Vec::new());
            }
            // Nothing is written before all requests count as ended.
            for id in rows.iter().chain(&helpers) {
                refusal = open_work(tx, id)?;
                if refusal.is_some() {
                    return Ok(Vec::new());
                }
            }
            for ids in [&rows, &helpers] {
                retire(tx, ids, media_root)?;
                delete_rows(tx, ids)?;
            }
            delete_unused_prompts(tx)?;
            rows[1..].sort_unstable();
            rows.extend(helpers);
            Ok(rows)
        })?;
        refusal.map_or(Ok(removed), Err)
    }

    /// Forgets files that are gone, or that somebody needs.
    ///
    /// # Errors
    ///
    /// If the file does not work.
    pub fn forget_left_files(&mut self, files: &[LeftFile]) -> Result<(), StoreError> {
        self.write(|tx| {
            for file in files {
                meta::delete(tx, &file.key)?;
            }
            Ok(())
        })
    }
}

impl Reader {
    /// The files with long outputs of deleted chats.
    ///
    /// # Errors
    ///
    /// If the file does not work.
    pub fn left_archives(&self) -> Result<Vec<LeftFile>, StoreError> {
        self.left_files(ARCHIVE_PREFIX)
    }

    /// The files that came with the requests of deleted chats.
    ///
    /// # Errors
    ///
    /// If the file does not work.
    pub fn left_media(&self) -> Result<Vec<LeftFile>, StoreError> {
        self.left_files(MEDIA_PREFIX)
    }

    fn left_files(&self, prefix: &str) -> Result<Vec<LeftFile>, StoreError> {
        self.read(|conn| {
            let mut query = conn.prepare_cached(
                "SELECT key, value FROM state_meta WHERE key >= ?1 AND key < ?1 || char(0x10ffff)",
            )?;
            let notes =
                query.query_map([prefix], |row| Ok((row.get(0)?, row.get::<_, String>(1)?)))?;
            let files = notes.map(|note| {
                let (key, value) = note?;
                let value = Json::parse(&value)?;
                Ok(LeftFile { key, value })
            });
            files.collect()
        })
    }
}

fn list(ids: &[String]) -> String {
    serde_json::Value::from(ids).to_string()
}

/// The chats that these gave a task to, and their helpers.
fn helpers_of(conn: &Connection, chats: &[String]) -> Result<Vec<String>, StoreError> {
    let from = mark("sessions", DELEGATE_FROM);
    let mut query = conn.prepare_cached(&format!(
        "SELECT id FROM sessions WHERE {from} IN (SELECT value FROM json_each(?1))
             OR (parent_session_id IN (SELECT value FROM json_each(?1)) AND {from} IS NOT NULL)"
    ))?;
    let mut helpers = BTreeSet::new();
    let mut next = chats.to_vec();
    while !next.is_empty() {
        let found = query.query_map([list(&next)], |row| row.get::<_, String>(0))?;
        next = Vec::new();
        for id in found {
            let id = id?;
            if !chats.contains(&id) && helpers.insert(id.clone()) {
                next.push(id);
            }
        }
    }
    Ok(helpers.into_iter().collect())
}

/// The refusal for a chat with work that did not end.
fn open_work(conn: &Connection, id: &str) -> Result<Option<NoRemoval>, StoreError> {
    let states = conn
        .prepare_cached(
            "SELECT status FROM session_admissions WHERE target_session_id = ?1 AND status != 'terminal'
             UNION SELECT status FROM worker_executions WHERE session_id = ?1 AND status != 'terminal'",
        )?
        .query_map([id], |row| row.get(0))?
        .collect::<Result<HashSet<String>, _>>()?;
    Ok(if states.is_empty() {
        None
    } else if states.contains("unknown") {
        Some(NoRemoval::Unknown)
    } else {
        Some(NoRemoval::Busy)
    })
}

fn delete_rows(tx: &Transaction<'_>, ids: &[String]) -> Result<(), StoreError> {
    let ids = list(ids);
    for change in [
        "DELETE FROM messages WHERE session_id",
        "UPDATE sessions SET parent_session_id = NULL WHERE parent_session_id",
        "DELETE FROM sessions WHERE id",
    ] {
        tx.prepare_cached(&format!("{change} IN (SELECT value FROM json_each(?))"))?
            .execute([&ids])?;
    }
    Ok(())
}

/// Writes all notes about the chats, and deletes what belongs to them outside their own tables.
/// Hermes: `retire_sessions`.
fn retire(tx: &Transaction<'_>, ids: &[String], media_root: &str) -> Result<(), StoreError> {
    if ids.is_empty() {
        return Ok(());
    }
    note_archives(tx, ids)?;
    for id in ids {
        retire_requests(tx, id, media_root)?;
        retire_work(tx, id)?;
    }
    forget_words_in_changes(tx, ids)?;
    for id in ids {
        retire_place(tx, id)?;
    }
    let ids = list(ids);
    for sql in [
        "DELETE FROM gateway_routing WHERE json_valid(entry_json)
             AND json_extract(entry_json, '$.session_id') IN (SELECT value FROM json_each(?))",
        // `SQLite` uses `idx_state_meta_local_policy_target` only for these exact texts.
        "DELETE FROM state_meta WHERE key GLOB 'gateway.local_policy.v1:*'
             AND (CASE WHEN json_valid(value) THEN json_extract(value, '$.entry.session_id') END)
                 IN (SELECT value FROM json_each(?))",
    ] {
        tx.prepare_cached(sql)?.execute([&ids])?;
    }
    tx.prepare_cached(
        "DELETE FROM state_meta WHERE key GLOB ? AND value IN (SELECT value FROM json_each(?))",
    )?
    .execute((format!("{DECLARED_PREFIX}*"), &ids))?;
    Ok(())
}

/// The names of the files are only in the messages.
fn note_archives(tx: &Transaction<'_>, ids: &[String]) -> Result<(), StoreError> {
    let sql = format!(
        "SELECT content, api_content FROM messages
         WHERE session_id IN (SELECT value FROM json_each(?)) AND ({NAMES_AN_ARCHIVE})"
    );
    for row in Row::all(tx, &sql, [list(ids)])? {
        for text in ["content", "api_content"].map(|name| row.text(name)) {
            for archive in archives_in(text.unwrap_or_default()) {
                let name = archive.strip_prefix("cache/spillover/").unwrap_or(&archive);
                let key = format!("{ARCHIVE_PREFIX}{name}");
                meta::set_if_missing(tx, &key, Json::from(name).as_str())?;
            }
        }
    }
    Ok(())
}

/// The digest of a request stays, for the same request again. The words and the history in it do not.
fn retire_requests(tx: &Transaction<'_>, id: &str, media_root: &str) -> Result<(), StoreError> {
    let sql = "SELECT * FROM session_admissions WHERE target_session_id = ?";
    for row in Row::all(tx, sql, [id])? {
        let text = |name| row.text(name).unwrap_or_default();
        let admission = text("admission_id");
        note_media(tx, &row, media_root)?;
        shorten_result(tx, admission)?;
        let mut note = row.every_cell()?;
        note.insert("payload_json", "{}".into());
        note.insert("lineage_json", "[]".into());
        note.insert("retired_at", Timestamp::now().as_secs_f64().into());
        set(tx, &format!("{ADMISSION_PREFIX}{admission}"), &note)?;
        let key = terminal_identity_key(text("principal_id"), id, text("request_id"));
        meta::set(tx, &key, Json::from(admission).as_str())?;
    }
    tx.prepare_cached("DELETE FROM session_admissions WHERE target_session_id = ?")?
        .execute([id])?;
    Ok(())
}

fn set(tx: &Transaction<'_>, key: &str, value: &JsonObject) -> Result<(), StoreError> {
    Ok(meta::set(tx, key, &for_cell(&canonical(&value.into())))?)
}

fn note_media(tx: &Transaction<'_>, row: &Row, media_root: &str) -> Result<(), StoreError> {
    let payload = Json::parse(row.text("payload_json").unwrap_or_default())?;
    let media = |part: &str| payload.get(part)?.get("media")?.to_items();
    let mut files: Vec<Json> = ["attachments_v1", "native_text_v1", "api_turn_v1"]
        .into_iter()
        .filter_map(media)
        .flatten()
        .collect();
    if row
        .text("request_id")
        .unwrap_or_default()
        .starts_with("hosted:")
        && let Some(text) = payload.get("text").and_then(|text| text.to_text())
    {
        let mut paths = HashSet::new();
        let root = Path::new(media_root);
        collect_hosted_document_paths(&text.to_string_lossy(), root, &mut paths);
        files.extend(paths.into_iter().filter_map(|path| {
            let digest = Path::new(&path).parent()?.file_name()?.to_str()?;
            let file = [("path", &*path), ("sha256", digest)];
            let file = file.map(|(name, value)| (name.into(), value.into()));
            Some(Json::from(&JsonObject::from_iter(file)))
        }));
    }
    for file in files {
        let Some(path) = file.get("path").and_then(|path| path.to_text()) else {
            continue;
        };
        let digest = base16ct::lower::encode_string(&Sha256::digest(path.as_bytes()));
        meta::set_if_missing(tx, &format!("{MEDIA_PREFIX}{digest}"), file.as_str())?;
    }
    Ok(())
}

/// Only the last report of a program that did work for the chat stays. Its other ones have texts of the chat.
fn retire_work(tx: &Transaction<'_>, id: &str) -> Result<(), StoreError> {
    let finish = Json::parse(r#"{"operation": "execution.finish", "payload": {}}"#)?;
    let finish = fingerprint(id, &finish);
    let sql = "SELECT * FROM worker_executions WHERE session_id = ?";
    for row in Row::all(tx, sql, [id])? {
        let execution = row.text("execution_id").unwrap_or_default();
        let sql = "SELECT sequence, payload_digest, result_json FROM worker_receipts
                   WHERE execution_id = ? ORDER BY sequence";
        let reports = Row::all(tx, sql, [execution])?.into_iter().map(|report| {
            let is_last = report.text("payload_digest") == Some(&finish);
            let mut report = report.every_cell()?;
            if !is_last {
                report.insert("result_json", serde_json::Value::Null.into());
            }
            Ok::<_, StoreError>(Json::from(&report))
        });
        let reports = reports.collect::<Result<Vec<_>, _>>()?;
        let mut note = row.every_cell()?;
        note.insert("receipts", reports.iter().collect());
        note.insert("retired_at", Timestamp::now().as_secs_f64().into());
        set(tx, &format!("{WORKER_PREFIX}{execution}"), &note)?;
        tx.prepare_cached("DELETE FROM worker_receipts WHERE execution_id = ?")?
            .execute([execution])?;
        tx.prepare_cached("DELETE FROM state_meta WHERE key >= ?1 AND key < ?1 || char(0x10ffff)")?
            .execute([format!("worker-annotations:{execution}:")])?;
    }
    tx.prepare_cached("DELETE FROM worker_executions WHERE session_id = ?")?
        .execute([id])?;
    Ok(())
}

/// The notes about changes of a chat can have words of it.
fn forget_words_in_changes(tx: &Transaction<'_>, ids: &[String]) -> Result<(), StoreError> {
    let sql = "SELECT key, value FROM state_meta WHERE key GLOB 'gateway.mutation.v1.*' AND
        CASE WHEN json_valid(value) THEN (
            json_extract(value, '$.result.session_id') IN (SELECT value FROM json_each(?1))
            OR json_extract(value, '$.result.target_message.session_id') IN (SELECT value FROM json_each(?1))
            OR json_extract(value, '$.result.target_session_id') IN (SELECT value FROM json_each(?1))
            OR json_extract(value, '$.result.previous_target_session_id') IN (SELECT value FROM json_each(?1))
        ) END";
    for row in Row::all(tx, sql, [list(ids)])? {
        let note = Json::parse(row.text("value").unwrap_or_default())?;
        let Some(mut note) = note.to_object() else {
            continue;
        };
        let Some(mut result) = note.get("result").and_then(Json::to_object) else {
            continue;
        };
        let words = ["target_message", "summary", "title"];
        let words = words.map(|name| result.get(name).is_some().then_some(name));
        if words.iter().all(Option::is_none) {
            continue;
        }
        for name in words.into_iter().flatten() {
            result.insert(name, serde_json::Value::Null.into());
        }
        note.insert("result", Json::from(&result));
        set(tx, row.text("key").unwrap_or_default(), &note)?;
    }
    Ok(())
}

/// Nothing makes the chat again after this, and no place leads to it.
fn retire_place(tx: &Transaction<'_>, id: &str) -> Result<(), StoreError> {
    let note = JsonObject::from_iter([
        ("retired_at".into(), Timestamp::now().as_secs_f64().into()),
        ("own".into(), true.into()),
    ]);
    // An older note without `own` can be the only one of another profile.
    tx.prepare_cached(
        "INSERT INTO state_meta(key, value) VALUES (?, ?) ON CONFLICT(key) DO UPDATE SET value = CASE
             WHEN NOT json_valid(state_meta.value) THEN json_remove(excluded.value, '$.own')
             WHEN json_extract(state_meta.value, '$.own') IS NOT NULL
                 OR json_extract(state_meta.value, '$.expires') THEN excluded.value
             ELSE json_remove(excluded.value, '$.own') END",
    )?
    .execute((format!("{RETIRED_PREFIX}{id}"), Json::from(&note).as_str()))?;
    for prefix in [
        SETTINGS_PREFIX,
        QUEUE_HOLD_PREFIX,
        "codex.persistent_turn.v1.",
        CLOSE_PREFIX,
        PROMPTS_PREFIX,
        BINDING_PREFIX,
    ] {
        meta::delete(tx, &format!("{prefix}{id}"))?;
    }
    // A longer key belongs to a chat whose name starts with this one.
    tx.prepare_cached(
        "DELETE FROM state_meta WHERE key >= ?1 AND key < ?1 || char(0x10ffff)
             AND instr(substr(key, length(?1) + 1), ':') = 0",
    )?
    .execute([format!("provider_outage:{id}:")])?;
    Ok(())
}
