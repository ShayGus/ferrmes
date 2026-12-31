//! The address of a chat in `gateway_routing`, and the open of a channel chat.
//!
//! The statements that skip a retired route are from Hermes Agent v1.0.8,
//! copyright 2025 Nous Research, MIT (`test-kit/HERMES-LICENSE`):
//! `persistence/sqlite/gateway/routing.py` and `persistence/sqlite/gateway/_routes.py`.

use std::{
    fs,
    path::{Path, PathBuf},
};

use ferrmes_types::{SessionId, Source};
use rusqlite::{OptionalExtension, Transaction, named_params};

use super::{CREATE, RETIRED_PREFIX, local::WAIT, permissions::yolo_state};
use crate::{
    Reader, Store, StoreError,
    files::{folder_of, resolved},
};

/// How long a sweep fence keeps a route out. `RETRY_HORIZON_S` in Hermes.
const FENCE_HORIZON_SECS: f64 = 7.0 * 86_400.0;
/// A route retired in the shared index, beside the session marker. `ROUTE_FENCE_PREFIX` in Hermes.
const ROUTE_FENCE_PREFIX: &str = "gateway.retired_route.v1.";
/// `route_retired_sql` of Hermes. `json_extract` raises on text that is not JSON, also behind `AND`, so each
/// read of a stored marker sits in `json_valid`.
const ROUTE_RETIRED_SQL: &str = "(
    EXISTS (SELECT 1 FROM state_meta m
             WHERE m.key = :retired_prefix || json_extract(:entry, '$.session_id')
               AND (:ns = 'main' OR NOT CASE WHEN json_valid(m.value)
                                             THEN json_extract(m.value, '$.own') IS NOT NULL
                                             ELSE 0 END))
    OR EXISTS (SELECT 1 FROM state_meta f
                WHERE f.key = :fence_prefix || :ns || ':' || json_extract(:entry, '$.session_id')
                  AND NOT CASE WHEN json_valid(f.value)
                               THEN coalesce(json_extract(f.value, '$.expires')
                                             AND json_extract(f.value, '$.retired_at') < :now - :horizon, 0)
                               ELSE 0 END
                  AND (:ns != 'main' OR NOT EXISTS (
                          SELECT 1 FROM sessions s
                          WHERE s.id = json_extract(:entry, '$.session_id')))))";
/// A subagent row that no chat adopted. `is_delegate_child_row` of Hermes, in the SQL form `_DELEGATE_CHILD_SQL`.
pub(super) const DELEGATE_CHILD_SQL: &str = "(
          (COALESCE(json_extract((CASE WHEN json_valid(s.model_config) THEN s.model_config ELSE json_object() END), '$._delegate_from'), '') <> ''
           OR COALESCE(s.created_source, '') = 'subagent')
          AND json_extract((CASE WHEN json_valid(s.model_config) THEN s.model_config ELSE json_object() END), '$._reset_from') IS NULL
          AND json_extract((CASE WHEN json_valid(s.model_config) THEN s.model_config ELSE json_object() END), '$._chat_adopted') IS NULL)";

/// An accidental end, such as the end of the program, also counts as open here.
const END_FOR_SWITCH: &str = "UPDATE sessions SET ended_at = ?, end_reason = 'session_switch'
     WHERE id = ? AND (ended_at IS NULL OR end_reason IN
         ('agent_close', 'ws_orphan_reap', 'superseded_by_resume', 'startup_orphan_reap'))";
/// Gives a part of a chat to the conversation of a route.
const TAKE_OVER: &str = "UPDATE sessions
     SET session_key = :route, source = :source, user_id = :user, chat_id = :chat, chat_type = :chat_type,
         thread_id = :thread, display_name = COALESCE(:name, display_name),
         origin_json = COALESCE(:origin, origin_json), transport_profile = COALESCE(:transport, transport_profile)
     WHERE id = :id";

/// One row of `gateway_routing`. `entry_json` is the text Hermes stored, not a parsed copy.
#[derive(Clone, Debug, PartialEq)]
pub struct RoutingEntry {
    pub scope: String,
    pub session_key: String,
    pub entry_json: String,
    pub updated_at: f64,
}

/// A channel chat to open or to make. The route text is stored as given.
#[derive(Clone, Debug)]
pub struct ChannelOpen {
    pub id: SessionId,
    pub platform: Source,
    pub route_key: String,
    pub scope: String,
    pub chat_type: Option<String>,
    pub chat_id: Option<String>,
    pub thread_id: Option<String>,
    pub user_id: Option<String>,
    pub display_name: Option<String>,
    pub origin_json: Option<String>,
    pub profile_name: Option<String>,
    pub transport_profile: Option<String>,
    pub entry_json: String,
    pub updated_at: f64,
}

/// The chat a channel open found or made, with the fields a later turn must still have.
#[derive(Clone, Debug, PartialEq)]
pub struct OpenedChannel {
    pub id: SessionId,
    pub created: bool,
    pub platform: String,
    pub chat_type: Option<String>,
    pub chat_id: Option<String>,
    pub thread_id: Option<String>,
    pub user_id: Option<String>,
    pub route_key: String,
    pub yolo: Option<bool>,
    pub entry_json: String,
    pub scope: String,
}

impl Store {
    /// Writes one route, or replaces the text of the same key. An empty key or an empty text writes nothing.
    /// A route whose chat was deleted is left out, as `upsert_routing_entry` of Hermes does.
    ///
    /// This does not write `sessions.json`. Migration is one-way (`ferrmes-mma.30`).
    ///
    /// # Errors
    ///
    /// If the file does not work.
    pub fn upsert_routing_entry(
        &mut self,
        route: &str,
        scope: &str,
        entry_json: &str,
        updated_at: f64,
    ) -> Result<(), StoreError> {
        if route.is_empty() || entry_json.is_empty() {
            return Ok(());
        }
        self.write_for(WAIT, |tx| {
            upsert_route(tx, route, scope, entry_json, updated_at).map(|_| ())
        })
    }

    /// Removes one route. Another route, and the chat row, stay. A missing route removes nothing.
    ///
    /// This does not write `sessions.json`.
    ///
    /// # Errors
    ///
    /// If the file does not work.
    pub fn delete_routing_entry(&mut self, route: &str, scope: &str) -> Result<bool, StoreError> {
        if route.is_empty() {
            return Ok(false);
        }
        self.write_for(WAIT, |tx| {
            let removed = tx
                .prepare_cached("DELETE FROM gateway_routing WHERE scope = ? AND session_key = ?")?
                .execute((scope, route))?;
            Ok(removed > 0)
        })
    }

    /// Opens the live chat of a route, or makes the chat and its route in one write.
    ///
    /// A live chat keeps its platform, chat type, chat id, thread id, user id, route key and `/yolo`.
    /// A route that exists only in `sessions/sessions.json` is read from that file and is not written back
    /// there. A missing or deleted chat is not brought back under its old id.
    ///
    /// # Errors
    ///
    /// If the route or its text is empty, if the chat was deleted, or if the file does not work.
    pub fn open_channel_session(
        &mut self,
        open: &ChannelOpen,
    ) -> Result<OpenedChannel, StoreError> {
        if open.route_key.is_empty() || open.entry_json.is_empty() {
            return Err(StoreError::NotWritable(
                "a channel session needs a route key and a route text".to_owned(),
            ));
        }
        let home = self.home_dir();
        let profile = self.profile_for_new_chat(open.profile_name.as_deref());
        self.write(|tx| open_channel(tx, open, &home, profile.as_deref()))
    }

    /// Starts the chat of a route new. The chat `old` ends and keeps its messages, and `open.id` is its child.
    ///
    /// # Errors
    ///
    /// If the route or its text is empty, if the new chat is there or was deleted, or if the file does not work.
    pub fn reset_channel_session(
        &mut self,
        open: &ChannelOpen,
        old: &SessionId,
    ) -> Result<OpenedChannel, StoreError> {
        let profile = self.profile_for_new_chat(open.profile_name.as_deref());
        self.write(|tx| {
            let ended = tx
                .prepare_cached(
                    "UPDATE sessions SET ended_at = ?, end_reason = 'session_reset'
                     WHERE id = ? AND ended_at IS NULL",
                )?
                .execute((open.updated_at, old.as_str()))?;
            if ended > 0 {
                tx.prepare_cached(super::local::COUNT_RESET)?
                    .execute([old.as_str()])?;
            }
            create_channel(tx, open, profile.as_deref(), Some(old))
        })
    }

    /// Leads a route from the chat `old` to the chat `to.id`, which goes on. `None`: the route has another chat now.
    ///
    /// # Errors
    ///
    /// If the route or its text is empty, if the chat was deleted, or if the file does not work.
    pub fn switch_channel_session(
        &mut self,
        to: &ChannelOpen,
        old: &SessionId,
    ) -> Result<Option<OpenedChannel>, StoreError> {
        self.write(|tx| {
            let now = route_row(tx, &to.route_key, &to.scope)?;
            let now = now.and_then(|entry| session_id_of(&entry.entry_json));
            if now.as_deref() != Some(old.as_str()) {
                return Ok(None);
            }
            if !upsert_route(tx, &to.route_key, &to.scope, &to.entry_json, to.updated_at)? {
                return Err(StoreError::Retired(to.id.clone()));
            }
            let ended = tx
                .prepare_cached(END_FOR_SWITCH)?
                .execute((to.updated_at, old.as_str()))?;
            if ended > 0 {
                tx.prepare_cached(super::local::COUNT_RESET)?
                    .execute([old.as_str()])?;
            }
            let id = to.id.as_str();
            super::local::open_again(tx, id)?;
            let mut parts = super::leases::earlier_parts(tx, id)?;
            parts.push(id.to_owned());
            for part in &parts {
                tx.prepare_cached(TAKE_OVER)?.execute(named_params! {
                    ":id": part,
                    ":route": to.route_key,
                    ":source": to.platform.as_str(),
                    ":user": to.user_id,
                    ":chat": to.chat_id,
                    ":chat_type": to.chat_type,
                    ":thread": to.thread_id,
                    ":name": to.display_name,
                    ":origin": to.origin_json,
                    ":transport": to.transport_profile,
                })?;
            }
            opened_from_row(tx, id, &to.entry_json, &to.scope, &to.route_key, false).map(Some)
        })
    }

    fn home_dir(&self) -> PathBuf {
        self.options
            .home
            .clone()
            .unwrap_or_else(|| folder_of(self.path()).to_owned())
    }
}

impl Reader {
    /// The route text of one key in one scope. A key that `state.db` does not have is read from
    /// `sessions/sessions.json` when `scope` is that folder. The file is not changed. A list that
    /// cannot be read is no route, as the load of that file in Hermes is.
    ///
    /// # Errors
    ///
    /// If the database file does not work.
    pub fn routing_entry(
        &self,
        route: &str,
        scope: &str,
    ) -> Result<Option<RoutingEntry>, StoreError> {
        let home = self.home().map_or_else(
            || folder_of(self.database_path()).to_owned(),
            Path::to_owned,
        );
        self.read(|conn| {
            routing_entry(
                conn,
                route,
                scope,
                &home,
                ferrmes_types::Timestamp::now().as_secs_f64(),
            )
            .map(|found| found.map(|(entry, _source)| entry))
        })
    }
}

/// Where a route text was read. A file route is copied into `state.db` when its chat is still live.
#[derive(Clone, Copy, PartialEq, Eq)]
enum RouteSource {
    Database,
    Legacy,
}

fn routing_entry(
    conn: &rusqlite::Connection,
    route: &str,
    scope: &str,
    home: &Path,
    now: f64,
) -> Result<Option<(RoutingEntry, RouteSource)>, StoreError> {
    if let Some(entry) = route_row(conn, route, scope)? {
        return Ok(Some((entry, RouteSource::Database)));
    }
    if scope != sessions_scope(home) {
        return Ok(None);
    }
    Ok(legacy_entry(conn, route, scope, &sessions_file(home), now)?
        .map(|entry| (entry, RouteSource::Legacy)))
}

fn open_channel(
    tx: &Transaction<'_>,
    open: &ChannelOpen,
    home: &Path,
    profile: Option<&str>,
) -> Result<OpenedChannel, StoreError> {
    let stored = routing_entry(tx, &open.route_key, &open.scope, home, open.updated_at)?;
    if let Some((entry, source)) = stored.as_ref()
        && let Some(id) = session_id_of(&entry.entry_json)
        && live_session(tx, &id)?
    {
        if *source == RouteSource::Legacy {
            let wrote = upsert_route(
                tx,
                &open.route_key,
                &open.scope,
                &entry.entry_json,
                open.updated_at,
            )?;
            if !wrote {
                return Err(StoreError::NotWritable(
                    "the route was not saved".to_owned(),
                ));
            }
        }
        return opened_from_row(
            tx,
            &id,
            &entry.entry_json,
            &open.scope,
            &open.route_key,
            false,
        );
    }
    // A missing or ended row stays gone. The caller starts the next chat under its own id.
    create_channel(tx, open, profile, None)
}

fn create_channel(
    tx: &Transaction<'_>,
    open: &ChannelOpen,
    profile: Option<&str>,
    parent: Option<&SessionId>,
) -> Result<OpenedChannel, StoreError> {
    let id = open.id.clone();
    if session_id_of(&open.entry_json).as_deref() != Some(id.as_str()) {
        return Err(StoreError::NotWritable(
            "the route text names another chat".to_owned(),
        ));
    }
    if route_is_retired(tx, &open.route_key, &open.entry_json, open.updated_at)? {
        return Err(StoreError::Retired(id));
    }
    if session_exists(tx, id.as_str())? {
        return Err(StoreError::NotWritable(
            "the chat is already there".to_owned(),
        ));
    }
    // A route fence does not cover this store's own deleted id. `check_not_retired` does.
    super::check_not_retired(tx, &id)?;
    tx.prepare_cached(CREATE)?.execute(named_params! {
        ":id": id.as_str(),
        ":source": open.platform.as_str(),
        ":user_id": open.user_id,
        ":session_key": open.route_key,
        ":chat_id": open.chat_id,
        ":chat_type": open.chat_type,
        ":thread_id": open.thread_id,
        ":model": None::<String>,
        ":model_config": None::<String>,
        ":system_prompt_hash": None::<String>,
        ":parent": parent.map(SessionId::as_str),
        ":cwd": None::<String>,
        ":profile_name": profile,
        ":transport_profile": open.transport_profile,
        ":git_repo_root": None::<String>,
        ":origin_json": open.origin_json,
        ":display_name": open.display_name,
        ":started_at": open.updated_at,
    })?;
    let wrote = upsert_route(
        tx,
        &open.route_key,
        &open.scope,
        &open.entry_json,
        open.updated_at,
    )?;
    if !wrote {
        return Err(StoreError::Retired(id));
    }
    opened_from_row(
        tx,
        id.as_str(),
        &open.entry_json,
        &open.scope,
        &open.route_key,
        true,
    )
}

fn opened_from_row(
    conn: &rusqlite::Connection,
    id: &str,
    entry_json: &str,
    scope: &str,
    fallback_route: &str,
    created: bool,
) -> Result<OpenedChannel, StoreError> {
    let row = conn
        .prepare_cached(
            "SELECT source, chat_type, chat_id, thread_id, user_id, session_key
             FROM sessions WHERE id = ?",
        )?
        .query_row([id], |row| {
            Ok((
                row.get::<_, Option<String>>(0)?,
                row.get::<_, Option<String>>(1)?,
                row.get::<_, Option<String>>(2)?,
                row.get::<_, Option<String>>(3)?,
                row.get::<_, Option<String>>(4)?,
                row.get::<_, Option<String>>(5)?,
            ))
        })?;
    let (source, chat_type, chat_id, thread_id, user_id, route_key) = row;
    let parsed = serde_json::from_str::<serde_json::Value>(entry_json).ok();
    let text = |name: &str| {
        parsed.as_ref().and_then(|value| {
            value
                .get(name)
                .and_then(serde_json::Value::as_str)
                .filter(|text| !text.is_empty())
                .map(str::to_owned)
        })
    };
    let origin = |name: &str| {
        parsed.as_ref().and_then(|value| {
            value
                .pointer(&format!("/origin/{name}"))
                .and_then(serde_json::Value::as_str)
                .filter(|text| !text.is_empty())
                .map(str::to_owned)
        })
    };
    let column = |value: Option<String>| value.filter(|text| !text.is_empty());
    Ok(OpenedChannel {
        id: SessionId::new(id.to_owned()).map_err(|_| {
            StoreError::NotWritable("a channel session needs a session id".to_owned())
        })?,
        created,
        platform: column(source)
            .or_else(|| text("platform"))
            .or_else(|| origin("platform"))
            .unwrap_or_default(),
        chat_type: column(chat_type).or_else(|| text("chat_type").or_else(|| origin("chat_type"))),
        chat_id: column(chat_id).or_else(|| origin("chat_id").or_else(|| text("chat_id"))),
        thread_id: column(thread_id).or_else(|| origin("thread_id").or_else(|| text("thread_id"))),
        user_id: column(user_id).or_else(|| origin("user_id").or_else(|| text("user_id"))),
        route_key: column(route_key).unwrap_or_else(|| fallback_route.to_owned()),
        yolo: yolo_state(entry_json),
        entry_json: entry_json.to_owned(),
        scope: scope.to_owned(),
    })
}

fn upsert_route(
    tx: &Transaction<'_>,
    route: &str,
    scope: &str,
    entry_json: &str,
    updated_at: f64,
) -> Result<bool, StoreError> {
    if route.is_empty() || entry_json.is_empty() {
        return Ok(false);
    }
    let sql = format!(
        "INSERT INTO gateway_routing (scope, session_key, entry_json, updated_at)
         SELECT :scope, :key, :entry, :now WHERE NOT {ROUTE_RETIRED_SQL}
         ON CONFLICT(scope, session_key) DO UPDATE SET
             entry_json = excluded.entry_json,
             updated_at = excluded.updated_at"
    );
    let wrote = tx.prepare_cached(&sql)?.execute(named_params! {
        ":scope": scope,
        ":key": route,
        ":entry": entry_json,
        ":now": updated_at,
        ":ns": route_namespace(route),
        ":horizon": FENCE_HORIZON_SECS,
        ":retired_prefix": RETIRED_PREFIX,
        ":fence_prefix": ROUTE_FENCE_PREFIX,
    })?;
    Ok(wrote > 0)
}

fn route_is_retired(
    conn: &rusqlite::Connection,
    route: &str,
    entry_json: &str,
    now: f64,
) -> Result<bool, StoreError> {
    let sql = format!("SELECT {ROUTE_RETIRED_SQL}");
    let retired = conn.prepare_cached(&sql)?.query_row(
        named_params! {
            ":entry": entry_json,
            ":now": now,
            ":ns": route_namespace(route),
            ":horizon": FENCE_HORIZON_SECS,
            ":retired_prefix": RETIRED_PREFIX,
            ":fence_prefix": ROUTE_FENCE_PREFIX,
        },
        |row| row.get(0),
    )?;
    Ok(retired)
}

fn route_row(
    conn: &rusqlite::Connection,
    route: &str,
    scope: &str,
) -> Result<Option<RoutingEntry>, StoreError> {
    let row = conn
        .prepare_cached(
            "SELECT entry_json, updated_at FROM gateway_routing
             WHERE scope = ? AND session_key = ?",
        )?
        .query_row([scope, route], |row| {
            Ok(RoutingEntry {
                scope: scope.to_owned(),
                session_key: route.to_owned(),
                entry_json: row.get(0)?,
                updated_at: row.get(1)?,
            })
        })
        .optional()?;
    Ok(row)
}

fn live_session(conn: &rusqlite::Connection, id: &str) -> Result<bool, StoreError> {
    // A live chat is not ended, and it is not a subagent row the chat does not own.
    let sql = format!(
        "SELECT 1 FROM sessions s
         WHERE s.id = ?1 AND s.ended_at IS NULL AND s.end_reason IS NULL AND NOT {DELEGATE_CHILD_SQL}"
    );
    Ok(conn.prepare_cached(&sql)?.exists([id])?)
}

pub(super) fn session_exists(conn: &rusqlite::Connection, id: &str) -> Result<bool, StoreError> {
    let exists = conn
        .prepare_cached("SELECT 1 FROM sessions WHERE id = ?")?
        .exists([id])?;
    Ok(exists)
}

/// The `<ns>` slot of `agent:<ns>:...`. Any other key is `main`, as `route_namespace` of Hermes.
fn route_namespace(route: &str) -> &str {
    let mut parts = route.split(':');
    match (parts.next(), parts.next(), parts.next()) {
        (Some("agent"), Some(namespace), Some(_)) if !namespace.is_empty() => namespace,
        _ => "main",
    }
}

fn session_id_of(entry: &str) -> Option<String> {
    json_text(entry, "session_id")
}

fn json_text(entry: &str, name: &str) -> Option<String> {
    let value: serde_json::Value = serde_json::from_str(entry).ok()?;
    value
        .get(name)
        .and_then(serde_json::Value::as_str)
        .filter(|text| !text.is_empty())
        .map(str::to_owned)
}

fn sessions_file(home: &Path) -> PathBuf {
    home.join("sessions").join("sessions.json")
}

/// `Path.resolve` of the sessions folder: the scope Hermes writes on each route of this home.
fn sessions_scope(home: &Path) -> String {
    resolved(&home.join("sessions"))
        .to_string_lossy()
        .into_owned()
}

/// `True` when `value` could leave the sessions folder. `strict` is for a session id, which becomes a file name.
fn path_unsafe(value: &str, strict: bool) -> bool {
    if value.is_empty() {
        return false;
    }
    if value.contains("..") || (strict && (value.contains('/') || value.contains('\\'))) {
        return true;
    }
    if !strict && (value.starts_with('/') || value.starts_with('\\')) {
        return true;
    }
    let bytes = value.as_bytes();
    bytes.len() >= 2 && bytes[0].is_ascii_alphabetic() && bytes[1] == b':'
}

fn legacy_entry(
    conn: &rusqlite::Connection,
    route: &str,
    scope: &str,
    path: &Path,
    now: f64,
) -> Result<Option<RoutingEntry>, StoreError> {
    if route.is_empty() || route.starts_with('_') || path_unsafe(route, false) || !path.exists() {
        return Ok(None);
    }
    // Hermes logs a file it cannot read and goes on. One route read must not fail for that.
    let Ok(text) = fs::read_to_string(path) else {
        return Ok(None);
    };
    let text = text.strip_prefix('\u{feff}').unwrap_or(&text);
    // A damaged list is not a route. Hermes logs it and goes on, so a read still answers.
    let Ok(list) = serde_json::from_str::<serde_json::Value>(text) else {
        return Ok(None);
    };
    let Some(entry) = list.get(route).filter(|entry| entry.is_object()) else {
        return Ok(None);
    };
    let Some(session_id) = entry
        .get("session_id")
        .and_then(serde_json::Value::as_str)
        .filter(|id| !id.is_empty() && !path_unsafe(id, true))
    else {
        return Ok(None);
    };
    if entry
        .get("session_key")
        .and_then(serde_json::Value::as_str)
        .is_some_and(|key| key.is_empty() || path_unsafe(key, false))
    {
        return Ok(None);
    }
    let probe = format!(
        r#"{{"session_id":{}}}"#,
        serde_json::to_string(session_id).unwrap_or_default()
    );
    if route_is_retired(conn, route, &probe, now)? {
        return Ok(None);
    }
    let entry_json = serde_json::to_string(entry).unwrap_or_default();
    if entry_json.is_empty() {
        return Ok(None);
    }
    Ok(Some(RoutingEntry {
        scope: scope.to_owned(),
        session_key: route.to_owned(),
        entry_json,
        updated_at: 0.0,
    }))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::StoreOptions;
    use ferrmes_types::Source;

    const ROUTE: &str = "agent:main:telegram:dm:42";
    const OTHER: &str = "agent:main:telegram:group:-100";
    const SCOPE: &str = "/home/person/.hermes/sessions";
    const SESSION: &str = "20260101_120000_abcdef";
    const UPDATED: f64 = 1_700_000_000.0;

    fn home() -> (tempfile::TempDir, Store) {
        let folder = tempfile::tempdir().unwrap();
        let store = Store::open(
            &folder.path().join("state.db"),
            StoreOptions {
                home: Some(folder.path().to_owned()),
                ..StoreOptions::default()
            },
        )
        .unwrap();
        (folder, store)
    }

    fn entry(yolo: bool, yolo_toggle: Option<bool>) -> String {
        let toggle = match yolo_toggle {
            Some(true) => "true",
            Some(false) => "false",
            None => "null",
        };
        format!(
            r#"{{"session_key":"{ROUTE}","session_id":"{SESSION}","platform":"telegram","chat_type":"group","origin":{{"platform":"telegram","chat_id":"42","chat_type":"group","user_id":"7","thread_id":"9"}},"yolo":{yolo},"yolo_toggle":{toggle}}}"#
        )
    }

    fn seed_session(store: &Store, ended: bool) {
        let conn = rusqlite::Connection::open(store.path()).unwrap();
        conn.execute(
            "INSERT INTO sessions (id, source, user_id, session_key, chat_id, chat_type, thread_id, started_at, ended_at)
             VALUES (?1, 'telegram', '7', ?2, '42', 'group', '9', ?3, ?4)",
            (SESSION, ROUTE, UPDATED, if ended { Some(UPDATED) } else { None }),
        )
        .unwrap();
    }

    fn seed_route(store: &Store, scope: &str, route: &str, text: &str) {
        let conn = rusqlite::Connection::open(store.path()).unwrap();
        conn.execute(
            "INSERT INTO gateway_routing (scope, session_key, entry_json, updated_at) VALUES (?, ?, ?, ?)",
            (scope, route, text, UPDATED),
        )
        .unwrap();
    }

    fn rows(store: &Store) -> Vec<(String, String, String)> {
        let conn = rusqlite::Connection::open(store.path()).unwrap();
        let mut statement = conn
            .prepare("SELECT scope, session_key, entry_json FROM gateway_routing ORDER BY scope, session_key")
            .unwrap();
        statement
            .query_map([], |row| Ok((row.get(1)?, row.get(0)?, row.get(2)?)))
            .unwrap()
            .map(|row| {
                let (key, scope, text) = row.unwrap();
                (scope, key, text)
            })
            .collect()
    }

    fn open_for(id: &str, route: &str, text: &str) -> ChannelOpen {
        ChannelOpen {
            id: SessionId::new(id).unwrap(),
            platform: Source::new("telegram").unwrap(),
            route_key: route.to_owned(),
            scope: SCOPE.to_owned(),
            chat_type: Some("dm".to_owned()),
            chat_id: Some("other-chat".to_owned()),
            thread_id: Some("other-thread".to_owned()),
            user_id: Some("other-user".to_owned()),
            display_name: None,
            origin_json: None,
            profile_name: None,
            transport_profile: None,
            entry_json: text.to_owned(),
            updated_at: UPDATED,
        }
    }

    /// A route Hermes wrote in `state.db` opens with the same identity and `/yolo`, and another scope does not see it.
    #[test]
    fn hermes_state_db_route_opens_with_the_same_identity_and_yolo() {
        let (_folder, mut store) = home();
        let text = entry(false, Some(false));
        seed_session(&store, false);
        seed_route(&store, SCOPE, ROUTE, &text);
        let reader = store.reader().unwrap();
        assert_eq!(reader.routing_entry(ROUTE, "other-scope").unwrap(), None);
        let found = reader.routing_entry(ROUTE, SCOPE).unwrap().unwrap();
        assert_eq!(found.entry_json, text);
        assert_eq!(found.updated_at, UPDATED);
        let opened = store
            .open_channel_session(&open_for(SESSION, ROUTE, &text))
            .unwrap();
        assert!(!opened.created);
        assert_eq!(opened.platform, "telegram");
        assert_eq!(opened.chat_type.as_deref(), Some("group"));
        assert_eq!(opened.chat_id.as_deref(), Some("42"));
        assert_eq!(opened.thread_id.as_deref(), Some("9"));
        assert_eq!(opened.user_id.as_deref(), Some("7"));
        assert_eq!(opened.route_key, ROUTE);
        assert_eq!(opened.yolo, Some(false));
        assert_eq!(opened.entry_json, text);
        assert_eq!(
            rows(&store),
            vec![(SCOPE.to_owned(), ROUTE.to_owned(), text)]
        );
    }

    /// A route that exists only in `sessions.json` opens the same way, and the file stays as Hermes wrote it.
    #[test]
    fn legacy_sessions_json_route_opens_without_rewriting_the_file() {
        let (folder, mut store) = home();
        let text = entry(true, Some(true));
        let sessions = folder.path().join("sessions");
        fs::create_dir_all(&sessions).unwrap();
        let path = sessions.join("sessions.json");
        let file = format!(
            "{{\"_README\":\"not a route\",\"{ROUTE}\":{text},\"{OTHER}\":{{\"session_id\":\"retired-id\",\"platform\":\"telegram\"}}}}"
        );
        fs::write(&path, &file).unwrap();
        let before = fs::read(&path).unwrap();
        let scope = sessions_scope(folder.path());
        let conn = rusqlite::Connection::open(store.path()).unwrap();
        conn.execute(
            "INSERT INTO state_meta (key, value) VALUES (?1, '{\"retired_at\":1}')",
            (format!("{RETIRED_PREFIX}retired-id"),),
        )
        .unwrap();
        drop(conn);
        let reader = store.reader().unwrap();
        assert_eq!(reader.routing_entry("_README", &scope).unwrap(), None);
        assert_eq!(reader.routing_entry(OTHER, &scope).unwrap(), None);
        let found = reader.routing_entry(ROUTE, &scope).unwrap().unwrap();
        assert_eq!(found.entry_json, text);
        seed_route(
            &store,
            &scope,
            ROUTE,
            r#"{"session_id":"db-wins","platform":"telegram"}"#,
        );
        assert_eq!(
            reader
                .routing_entry(ROUTE, &scope)
                .unwrap()
                .unwrap()
                .entry_json,
            r#"{"session_id":"db-wins","platform":"telegram"}"#
        );
        let conn = rusqlite::Connection::open(store.path()).unwrap();
        conn.execute(
            "DELETE FROM gateway_routing WHERE session_key = ?1",
            [ROUTE],
        )
        .unwrap();
        drop(conn);
        seed_session(&store, false);
        let mut request = open_for(SESSION, ROUTE, &text);
        request.scope = scope.clone();
        let opened = store.open_channel_session(&request).unwrap();
        assert!(!opened.created);
        assert_eq!(opened.id.as_str(), SESSION);
        assert_eq!(opened.platform, "telegram");
        assert_eq!(opened.chat_type.as_deref(), Some("group"));
        assert_eq!(opened.chat_id.as_deref(), Some("42"));
        assert_eq!(opened.thread_id.as_deref(), Some("9"));
        assert_eq!(opened.user_id.as_deref(), Some("7"));
        assert_eq!(opened.route_key, ROUTE);
        assert_eq!(opened.yolo, Some(true));
        let conn = rusqlite::Connection::open(store.path()).unwrap();
        let stored: String = conn
            .query_row(
                "SELECT entry_json FROM gateway_routing WHERE scope = ?1 AND session_key = ?2",
                (scope.clone(), ROUTE),
                |row| row.get(0),
            )
            .unwrap();
        assert_eq!(stored, text);
        drop(conn);
        let fresh = r#"{"session_id":"fresh-id","platform":"telegram"}"#;
        let mut created = open_for("fresh-id", "agent:main:telegram:dm:new", fresh);
        created.scope = scope;
        store.open_channel_session(&created).unwrap();
        assert_eq!(fs::read(&path).unwrap(), before);
        assert!(!folder.path().join("sessions.json").exists());
    }

    /// The second save of a key updates that row. An empty save writes nothing. A deleted chat is not written again.
    #[test]
    fn upsert_routing_entry_updates_one_row_and_skips_a_retired_session() {
        let (_folder, mut store) = home();
        let first = r#"{"session_id":"one","platform":"telegram"}"#;
        let second = r#"{"session_id":"one","platform":"telegram","yolo_toggle":false}"#;
        store
            .upsert_routing_entry(ROUTE, SCOPE, first, UPDATED)
            .unwrap();
        store
            .upsert_routing_entry(ROUTE, SCOPE, second, UPDATED + 5.0)
            .unwrap();
        store
            .upsert_routing_entry(OTHER, "other-scope", first, UPDATED)
            .unwrap();
        store
            .upsert_routing_entry("", SCOPE, first, UPDATED)
            .unwrap();
        store
            .upsert_routing_entry(ROUTE, SCOPE, "", UPDATED)
            .unwrap();
        assert_eq!(
            rows(&store),
            vec![
                (SCOPE.to_owned(), ROUTE.to_owned(), second.to_owned()),
                ("other-scope".to_owned(), OTHER.to_owned(), first.to_owned()),
            ]
        );
        let reader = store.reader().unwrap();
        assert_eq!(
            reader
                .routing_entry(ROUTE, SCOPE)
                .unwrap()
                .unwrap()
                .updated_at,
            UPDATED + 5.0
        );
        let conn = rusqlite::Connection::open(store.path()).unwrap();
        conn.execute(
            "INSERT INTO state_meta (key, value) VALUES (?1, '{\"retired_at\":1}')",
            (format!("{RETIRED_PREFIX}gone"),),
        )
        .unwrap();
        drop(conn);
        store
            .upsert_routing_entry(
                ROUTE,
                "fresh-scope",
                r#"{"session_id":"gone","platform":"telegram"}"#,
                UPDATED,
            )
            .unwrap();
        assert!(
            rows(&store)
                .iter()
                .all(|(_, key, text)| !(key == ROUTE && text.contains("gone")))
        );
        assert_eq!(rows(&store).len(), 2);
    }

    /// A scoped marker, a route fence, a damaged marker and an old sweep fence follow Hermes.
    #[test]
    fn route_fences_follow_hermes() {
        let (_folder, mut store) = home();
        let conn = rusqlite::Connection::open(store.path()).unwrap();
        conn.execute(
            "INSERT INTO state_meta (key, value) VALUES (?1, '{\"retired_at\":1,\"own\":true}')",
            (format!("{RETIRED_PREFIX}owned"),),
        )
        .unwrap();
        conn.execute(
            "INSERT INTO state_meta (key, value) VALUES (?1, '{\"retired_at\":1}')",
            ("gateway.retired_route.v1.work:fenced",),
        )
        .unwrap();
        conn.execute(
            "INSERT INTO state_meta (key, value) VALUES (?1, 'not-json')",
            (format!("{RETIRED_PREFIX}broken"),),
        )
        .unwrap();
        conn.execute(
            "INSERT INTO state_meta (key, value) VALUES (?1, '{\"expires\":true,\"retired_at\":1}')",
            ("gateway.retired_route.v1.work:old",),
        )
        .unwrap();
        drop(conn);
        store
            .upsert_routing_entry(
                "agent:work:telegram:dm:owned",
                SCOPE,
                r#"{"session_id":"owned","platform":"telegram"}"#,
                UPDATED,
            )
            .unwrap();
        store
            .upsert_routing_entry(
                "agent:main:telegram:dm:owned",
                SCOPE,
                r#"{"session_id":"owned","platform":"telegram"}"#,
                UPDATED,
            )
            .unwrap();
        store
            .upsert_routing_entry(
                "agent:work:telegram:dm:fenced",
                SCOPE,
                r#"{"session_id":"fenced","platform":"telegram"}"#,
                UPDATED,
            )
            .unwrap();
        store
            .upsert_routing_entry(
                "agent:main:telegram:dm:broken",
                SCOPE,
                r#"{"session_id":"broken","platform":"telegram"}"#,
                UPDATED,
            )
            .unwrap();
        store
            .upsert_routing_entry(
                "agent:work:telegram:dm:old",
                SCOPE,
                r#"{"session_id":"old","platform":"telegram"}"#,
                UPDATED,
            )
            .unwrap();
        let after = rows(&store);
        assert!(
            after
                .iter()
                .any(|(_, key, _)| key == "agent:work:telegram:dm:owned")
        );
        assert!(
            after
                .iter()
                .all(|(_, key, _)| key != "agent:main:telegram:dm:owned")
        );
        assert!(
            after
                .iter()
                .all(|(_, key, _)| key != "agent:work:telegram:dm:fenced")
        );
        assert!(
            after
                .iter()
                .all(|(_, key, _)| key != "agent:main:telegram:dm:broken")
        );
        assert!(
            after
                .iter()
                .any(|(_, key, text)| key == "agent:work:telegram:dm:old" && text.contains("old"))
        );
    }

    /// Text that is not JSON is refused. A JSON value that is not an object is stored.
    #[test]
    fn a_route_text_that_is_not_json_is_refused() {
        let (_folder, mut store) = home();
        let error = store
            .upsert_routing_entry("agent:main:telegram:dm:bad", SCOPE, "not-json", UPDATED)
            .unwrap_err();
        assert!(matches!(error, StoreError::Sqlite(_)));
        store
            .upsert_routing_entry("agent:main:telegram:dm:list", SCOPE, "[]", UPDATED)
            .unwrap();
        assert!(
            rows(&store)
                .iter()
                .any(|(_, key, text)| key == "agent:main:telegram:dm:list" && text == "[]")
        );
    }

    /// A delete removes that route and leaves the other route and the chat row.
    #[test]
    fn delete_routing_entry_removes_only_that_route() {
        let (_folder, mut store) = home();
        let text = entry(false, None);
        seed_session(&store, false);
        seed_route(&store, SCOPE, ROUTE, &text);
        seed_route(&store, SCOPE, OTHER, r#"{"session_id":"keep"}"#);
        seed_route(&store, "other-scope", ROUTE, r#"{"session_id":"other"}"#);
        assert!(!store.delete_routing_entry("missing", SCOPE).unwrap());
        assert!(store.delete_routing_entry(ROUTE, SCOPE).unwrap());
        let left = rows(&store);
        assert_eq!(left.len(), 2);
        assert!(
            left.iter().any(|(scope, key, text)| {
                scope == SCOPE && key == OTHER && text.contains("keep")
            })
        );
        assert!(left.iter().any(|(scope, key, text)| {
            scope == "other-scope" && key == ROUTE && text.contains("other")
        }));
        let conn = rusqlite::Connection::open(store.path()).unwrap();
        let still: String = conn
            .query_row("SELECT id FROM sessions", [], |row| row.get(0))
            .unwrap();
        assert_eq!(still, SESSION);
    }

    /// A create writes the chat and the route together. A deleted id writes neither.
    #[test]
    fn channel_session_open_is_atomic() {
        let (folder, mut store) = home();
        let text = entry(false, Some(false));
        let mut request = open_for("new-chat", OTHER, &text);
        request.chat_type = Some("dm".to_owned());
        request.chat_id = Some("99".to_owned());
        request.thread_id = None;
        request.user_id = Some("5".to_owned());
        request.entry_json = r#"{"session_key":"agent:main:telegram:group:-100","session_id":"new-chat","platform":"telegram","chat_type":"dm","origin":{"chat_id":"99","user_id":"5"},"yolo":false,"yolo_toggle":false}"#.to_owned();
        let opened = store.open_channel_session(&request).unwrap();
        assert!(opened.created);
        assert_eq!(opened.id.as_str(), "new-chat");
        assert_eq!(opened.platform, "telegram");
        assert_eq!(opened.chat_type.as_deref(), Some("dm"));
        assert_eq!(opened.chat_id.as_deref(), Some("99"));
        assert_eq!(opened.thread_id, None);
        assert_eq!(opened.user_id.as_deref(), Some("5"));
        assert_eq!(opened.route_key, OTHER);
        assert_eq!(opened.yolo, Some(false));
        let conn = rusqlite::Connection::open(store.path()).unwrap();
        let count: i64 = conn
            .query_row("SELECT COUNT(*) FROM sessions", [], |row| row.get(0))
            .unwrap();
        assert_eq!(count, 1);
        drop(conn);
        let conn = rusqlite::Connection::open(store.path()).unwrap();
        conn.execute(
            "INSERT INTO state_meta (key, value) VALUES (?1, '{\"retired_at\":1}')",
            (format!("{RETIRED_PREFIX}retired-chat"),),
        )
        .unwrap();
        drop(conn);
        let conn = rusqlite::Connection::open(store.path()).unwrap();
        let stored: String = conn
            .query_row(
                "SELECT entry_json FROM gateway_routing WHERE session_key = ?1",
                [OTHER],
                |row| row.get(0),
            )
            .unwrap();
        assert_eq!(stored, request.entry_json);
        drop(conn);
        let refused_text = r#"{"session_id":"retired-chat","platform":"telegram"}"#;
        let refused = open_for(
            "retired-chat",
            "agent:main:telegram:dm:retired",
            refused_text,
        );
        let error = store.open_channel_session(&refused).unwrap_err();
        assert!(matches!(error, StoreError::Retired(_)));
        let conn = rusqlite::Connection::open(store.path()).unwrap();
        let sessions: i64 = conn
            .query_row(
                "SELECT COUNT(*) FROM sessions WHERE id = 'retired-chat'",
                [],
                |row| row.get(0),
            )
            .unwrap();
        let routes: i64 = conn
            .query_row(
                "SELECT COUNT(*) FROM gateway_routing WHERE session_key = 'agent:main:telegram:dm:retired'",
                [],
                |row| row.get(0),
            )
            .unwrap();
        assert_eq!((sessions, routes), (0, 0));
        assert!(
            !folder
                .path()
                .join("sessions")
                .join("sessions.json")
                .exists()
        );
    }

    /// An empty route or an empty route text writes nothing. A work fence writes nothing.
    #[test]
    fn an_empty_or_fenced_open_writes_nothing() {
        let (_folder, mut store) = home();
        let text = entry(false, Some(false));
        let mut no_route = open_for("unused-chat", OTHER, &text);
        no_route.route_key.clear();
        let error = store.open_channel_session(&no_route).unwrap_err();
        assert!(matches!(error, StoreError::NotWritable(_)));
        let mut no_text = open_for("unused-chat", "agent:main:telegram:dm:empty", &text);
        no_text.entry_json.clear();
        let error = store.open_channel_session(&no_text).unwrap_err();
        assert!(matches!(error, StoreError::NotWritable(_)));
        let matching = r#"{"session_id":"unused-chat","platform":"telegram"}"#;
        let mut matching_route = open_for("unused-chat", "agent:main:telegram:dm:empty", matching);
        matching_route.route_key.clear();
        let error = store.open_channel_session(&matching_route).unwrap_err();
        assert!(matches!(error, StoreError::NotWritable(_)));
        let conn = rusqlite::Connection::open(store.path()).unwrap();
        let extra: i64 = conn
            .query_row(
                "SELECT COUNT(*) FROM sessions WHERE id = 'unused-chat'",
                [],
                |row| row.get(0),
            )
            .unwrap();
        assert_eq!(extra, 0);
        conn.execute(
            "INSERT INTO state_meta (key, value) VALUES ('gateway.retired_route.v1.work:work-gone', '{\"retired_at\":1}')",
            [],
        )
        .unwrap();
        drop(conn);
        let fenced = open_for(
            "work-gone",
            "agent:work:telegram:dm:9",
            r#"{"session_id":"work-gone","platform":"telegram"}"#,
        );
        let error = store.open_channel_session(&fenced).unwrap_err();
        assert!(matches!(error, StoreError::Retired(_)));
        let conn = rusqlite::Connection::open(store.path()).unwrap();
        let fenced_rows: i64 = conn
            .query_row(
                "SELECT COUNT(*) FROM sessions WHERE id = 'work-gone'",
                [],
                |row| row.get(0),
            )
            .unwrap();
        assert_eq!(fenced_rows, 0);
    }

    /// A live chat whose route is only in `sessions.json` is copied into `state.db`. The file stays.
    #[test]
    fn legacy_route_of_a_live_chat_is_copied_into_state_db() {
        let (folder, mut store) = home();
        let text = entry(false, Some(false));
        seed_session(&store, false);
        let sessions = folder.path().join("sessions");
        fs::create_dir_all(&sessions).unwrap();
        let path = sessions.join("sessions.json");
        fs::write(&path, format!(r#"{{"{ROUTE}":{text}}}"#)).unwrap();
        let before = fs::read(&path).unwrap();
        let scope = sessions_scope(folder.path());
        let mut request = open_for(SESSION, ROUTE, &text);
        request.scope = scope.clone();
        let opened = store.open_channel_session(&request).unwrap();
        assert!(!opened.created);
        assert_eq!(opened.user_id.as_deref(), Some("7"));
        assert_eq!(opened.yolo, Some(false));
        let conn = rusqlite::Connection::open(store.path()).unwrap();
        let stored: String = conn
            .query_row(
                "SELECT entry_json FROM gateway_routing WHERE scope = ?1 AND session_key = ?2",
                (scope, ROUTE),
                |row| row.get(0),
            )
            .unwrap();
        assert_eq!(stored, text);
        assert_eq!(fs::read(&path).unwrap(), before);
    }

    /// A missing row, an ended reason, and a subagent row are not the chat the route names.
    #[test]
    fn a_missing_ended_or_delegate_row_is_not_reopened() {
        let (_folder, mut store) = home();
        let text = entry(false, Some(false));
        seed_route(&store, SCOPE, ROUTE, &text);
        let fresh = r#"{"session_id":"fresh-id","platform":"telegram"}"#;
        let opened = store
            .open_channel_session(&open_for("fresh-id", ROUTE, fresh))
            .unwrap();
        assert!(opened.created);
        assert_eq!(opened.id.as_str(), "fresh-id");
        let conn = rusqlite::Connection::open(store.path()).unwrap();
        let old: i64 = conn
            .query_row(
                "SELECT COUNT(*) FROM sessions WHERE id = ?1",
                [SESSION],
                |row| row.get(0),
            )
            .unwrap();
        assert_eq!(old, 0);
        conn.execute(
            "INSERT INTO sessions (id, source, created_source, started_at, session_key)
             VALUES ('child', 'telegram', 'subagent', 1, ?1)",
            [ROUTE],
        )
        .unwrap();
        conn.execute(
            "UPDATE gateway_routing SET entry_json = '{\"session_id\":\"child\"}' WHERE session_key = ?1",
            [ROUTE],
        )
        .unwrap();
        drop(conn);
        let next = r#"{"session_id":"next-id","platform":"telegram"}"#;
        let opened = store
            .open_channel_session(&open_for("next-id", ROUTE, next))
            .unwrap();
        assert_eq!(opened.id.as_str(), "next-id");
        let conn = rusqlite::Connection::open(store.path()).unwrap();
        conn.execute(
            "INSERT INTO sessions (id, source, started_at, end_reason) VALUES ('reasoned', 'telegram', 1, 'idle')",
            [],
        )
        .unwrap();
        drop(conn);
        seed_route(
            &store,
            SCOPE,
            "agent:main:telegram:dm:reason",
            r#"{"session_id":"reasoned"}"#,
        );
        let later = r#"{"session_id":"later-id","platform":"telegram"}"#;
        let opened = store
            .open_channel_session(&open_for(
                "later-id",
                "agent:main:telegram:dm:reason",
                later,
            ))
            .unwrap();
        assert_eq!(opened.id.as_str(), "later-id");
    }

    /// An older row with empty route columns still returns the fields stored in the route text.
    #[test]
    fn a_row_with_empty_columns_keeps_the_route_fields() {
        let (_folder, mut store) = home();
        let conn = rusqlite::Connection::open(store.path()).unwrap();
        conn.execute(
            "INSERT INTO sessions (id, source, started_at) VALUES (?1, '', 1)",
            [SESSION],
        )
        .unwrap();
        drop(conn);
        let text = entry(false, Some(false));
        seed_route(&store, SCOPE, ROUTE, &text);
        let opened = store
            .open_channel_session(&open_for(SESSION, ROUTE, &text))
            .unwrap();
        assert!(!opened.created);
        assert_eq!(opened.platform, "telegram");
        assert_eq!(opened.chat_id.as_deref(), Some("42"));
        assert_eq!(opened.chat_type.as_deref(), Some("group"));
        assert_eq!(opened.thread_id.as_deref(), Some("9"));
        assert_eq!(opened.user_id.as_deref(), Some("7"));
        assert_eq!(opened.route_key, ROUTE);
    }

    /// A damaged route row does not stop the next open, and a traversal id is not a route.
    #[test]
    fn a_damaged_route_and_an_unsafe_legacy_id_are_not_used() {
        let (folder, mut store) = home();
        seed_route(&store, SCOPE, ROUTE, "not-json");
        let fresh = r#"{"session_id":"fresh-id","platform":"telegram"}"#;
        let opened = store
            .open_channel_session(&open_for("fresh-id", ROUTE, fresh))
            .unwrap();
        assert_eq!(opened.id.as_str(), "fresh-id");
        let sessions = folder.path().join("sessions");
        fs::create_dir_all(&sessions).unwrap();
        let scope = sessions_scope(folder.path());
        fs::write(
            sessions.join("sessions.json"),
            r#"{"../out":{"session_id":"ok","platform":"telegram"},"agent:main:telegram:dm:bad":{"session_id":"../secret","platform":"telegram"},"spaces/1/threads/2":{"session_id":"ok-thread","session_key":"spaces/1/threads/2","platform":"telegram"}}"#,
        )
        .unwrap();
        let reader = store.reader().unwrap();
        assert_eq!(reader.routing_entry("../out", &scope).unwrap(), None);
        assert_eq!(
            reader
                .routing_entry("agent:main:telegram:dm:bad", &scope)
                .unwrap(),
            None
        );
        assert!(
            reader
                .routing_entry("spaces/1/threads/2", &scope)
                .unwrap()
                .is_some()
        );
    }

    /// This store's own deleted id does not come back, even on another route namespace.
    #[test]
    fn a_secondary_open_does_not_reuse_a_retired_id() {
        let (_folder, mut store) = home();
        let conn = rusqlite::Connection::open(store.path()).unwrap();
        conn.execute(
            "INSERT INTO state_meta (key, value) VALUES (?1, '{\"retired_at\":1,\"own\":true}')",
            (format!("{RETIRED_PREFIX}owned-id"),),
        )
        .unwrap();
        drop(conn);
        let request = open_for(
            "owned-id",
            "agent:work:telegram:dm:1",
            r#"{"session_id":"owned-id","platform":"telegram"}"#,
        );
        let error = store.open_channel_session(&request).unwrap_err();
        assert!(matches!(error, StoreError::Retired(_)));
        let conn = rusqlite::Connection::open(store.path()).unwrap();
        let count: i64 = conn
            .query_row(
                "SELECT COUNT(*) FROM sessions WHERE id = 'owned-id'",
                [],
                |row| row.get(0),
            )
            .unwrap();
        assert_eq!(count, 0);
    }

    /// A main route fence stops a missing chat and leaves a live chat alone.
    #[test]
    fn a_main_route_fence_stops_only_a_missing_chat() {
        let (_folder, mut store) = home();
        let conn = rusqlite::Connection::open(store.path()).unwrap();
        conn.execute(
            "INSERT INTO state_meta (key, value) VALUES
             ('gateway.retired_route.v1.main:gone', '{\"retired_at\":1}'),
             ('gateway.retired_route.v1.main:kept', '{\"retired_at\":1}')",
            [],
        )
        .unwrap();
        conn.execute(
            "INSERT INTO sessions (id, source, started_at) VALUES ('kept', 'telegram', 1)",
            [],
        )
        .unwrap();
        drop(conn);
        store
            .upsert_routing_entry(
                "agent:main:telegram:dm:gone",
                SCOPE,
                r#"{"session_id":"gone"}"#,
                UPDATED,
            )
            .unwrap();
        store
            .upsert_routing_entry(
                "agent:main:telegram:dm:kept",
                SCOPE,
                r#"{"session_id":"kept"}"#,
                UPDATED,
            )
            .unwrap();
        let saved = rows(&store);
        assert!(
            saved
                .iter()
                .all(|(_, key, _)| key != "agent:main:telegram:dm:gone")
        );
        assert!(
            saved
                .iter()
                .any(|(_, key, _)| key == "agent:main:telegram:dm:kept")
        );
    }

    /// A sweep fence that has not aged out hides the route on a save and on a file read.
    #[test]
    fn an_unexpired_sweep_fence_hides_the_route() {
        let (folder, mut store) = home();
        let now = ferrmes_types::Timestamp::now().as_secs_f64();
        let conn = rusqlite::Connection::open(store.path()).unwrap();
        conn.execute(
            "INSERT INTO state_meta (key, value) VALUES (?1, ?2)",
            (
                "gateway.retired_route.v1.work:fresh",
                format!(r#"{{"expires":true,"retired_at":{now}}}"#),
            ),
        )
        .unwrap();
        drop(conn);
        store
            .upsert_routing_entry(
                "agent:work:telegram:dm:fresh",
                SCOPE,
                r#"{"session_id":"fresh"}"#,
                now,
            )
            .unwrap();
        assert!(
            rows(&store)
                .iter()
                .all(|(_, key, _)| key != "agent:work:telegram:dm:fresh")
        );
        let sessions = folder.path().join("sessions");
        fs::create_dir_all(&sessions).unwrap();
        fs::write(
            sessions.join("sessions.json"),
            r#"{"agent:work:telegram:dm:fresh":{"session_id":"fresh","platform":"telegram"}}"#,
        )
        .unwrap();
        let scope = sessions_scope(folder.path());
        let conn = rusqlite::Connection::open(store.path()).unwrap();
        conn.execute(
            "INSERT INTO state_meta (key, value) VALUES (?1, ?2)",
            (
                format!("{ROUTE_FENCE_PREFIX}work:file-id"),
                format!(r#"{{"expires":true,"retired_at":{now}}}"#),
            ),
        )
        .unwrap();
        drop(conn);
        fs::write(
            sessions.join("sessions.json"),
            r#"{"agent:work:telegram:dm:file":{"session_id":"file-id","platform":"telegram"}}"#,
        )
        .unwrap();
        assert_eq!(
            store
                .reader()
                .unwrap()
                .routing_entry("agent:work:telegram:dm:file", &scope)
                .unwrap(),
            None
        );
    }

    /// A damaged marker still fences a route in another namespace.
    #[test]
    fn a_damaged_marker_fences_a_secondary_route() {
        let (_folder, mut store) = home();
        let conn = rusqlite::Connection::open(store.path()).unwrap();
        conn.execute(
            "INSERT INTO state_meta (key, value) VALUES (?1, 'not-json')",
            (format!("{RETIRED_PREFIX}broken-work"),),
        )
        .unwrap();
        drop(conn);
        store
            .upsert_routing_entry(
                "agent:work:telegram:dm:broken",
                SCOPE,
                r#"{"session_id":"broken-work"}"#,
                UPDATED,
            )
            .unwrap();
        assert!(
            rows(&store)
                .iter()
                .all(|(_, key, _)| key != "agent:work:telegram:dm:broken")
        );
    }

    /// A subagent marker is not the chat, unless the chat owns that row. An ended row is not live.
    #[test]
    fn a_delegate_marker_is_not_the_chat_unless_the_chat_owns_it() {
        let (_folder, mut store) = home();
        let conn = rusqlite::Connection::open(store.path()).unwrap();
        conn.execute(
            "INSERT INTO sessions (id, source, started_at, model_config) VALUES
             ('delegated', 'telegram', 1, '{\"_delegate_from\":\"parent\"}'),
             ('reset', 'telegram', 1, '{\"_delegate_from\":\"parent\",\"_reset_from\":\"parent\"}'),
             ('adopted', 'telegram', 1, '{\"_delegate_from\":\"parent\",\"_chat_adopted\":true}'),
             ('ended', 'telegram', 1, NULL)",
            [],
        )
        .unwrap();
        conn.execute("UPDATE sessions SET ended_at = 1 WHERE id = 'ended'", [])
            .unwrap();
        drop(conn);
        for (id, route, live) in [
            ("delegated", "agent:main:telegram:dm:delegated", false),
            ("reset", "agent:main:telegram:dm:reset", true),
            ("adopted", "agent:main:telegram:dm:adopted", true),
            ("ended", "agent:main:telegram:dm:ended", false),
        ] {
            seed_route(&store, SCOPE, route, &format!(r#"{{"session_id":"{id}"}}"#));
            let next = format!("next-{id}");
            let opened = store
                .open_channel_session(&open_for(
                    &next,
                    route,
                    &format!(r#"{{"session_id":"{next}","platform":"telegram"}}"#),
                ))
                .unwrap();
            assert_eq!(opened.id.as_str() == id, live, "{id}");
        }
    }

    /// The route text must name the new chat, and an id that is already there is not written again.
    #[test]
    fn an_open_refuses_a_mismatched_or_existing_id() {
        let (_folder, mut store) = home();
        let mismatched = open_for("asked-id", ROUTE, r#"{"session_id":"other-id"}"#);
        let error = store.open_channel_session(&mismatched).unwrap_err();
        assert!(matches!(error, StoreError::NotWritable(_)));
        let conn = rusqlite::Connection::open(store.path()).unwrap();
        conn.execute(
            "INSERT INTO sessions (id, source, started_at) VALUES ('asked-id', 'telegram', 1)",
            [],
        )
        .unwrap();
        drop(conn);
        let existing = open_for("asked-id", ROUTE, r#"{"session_id":"asked-id"}"#);
        let error = store.open_channel_session(&existing).unwrap_err();
        assert!(matches!(error, StoreError::NotWritable(_)));
    }

    #[test]
    fn route_namespace_matches_hermes() {
        assert_eq!(route_namespace("agent:main:telegram:dm:1"), "main");
        assert_eq!(route_namespace("agent:work:telegram:dm:1"), "work");
        assert_eq!(route_namespace("telegram:dm:1"), "main");
        assert_eq!(route_namespace("agent:"), "main");
    }

    /// `/new` of Hermes: the old chat ends with `session_reset` and stays in the file, and the route leads to its child.
    #[test]
    fn a_reset_ends_the_chat_and_leads_the_route_to_a_new_one() {
        const NEXT: &str = "20260101_130000_fedcba";
        let (_folder, mut store) = home();
        store
            .open_channel_session(&open_for(SESSION, ROUTE, &entry(false, None)))
            .unwrap();
        let old = SessionId::new(SESSION).unwrap();
        let text = entry(false, None).replace(SESSION, NEXT);
        let made = store
            .reset_channel_session(&open_for(NEXT, ROUTE, &text), &old)
            .unwrap();
        assert_eq!(made.id.as_str(), NEXT);
        let conn = rusqlite::Connection::open(store.path()).unwrap();
        let row = |id: &str| {
            conn.query_row(
                "SELECT end_reason, parent_session_id FROM sessions WHERE id = ?",
                [id],
                |row| {
                    Ok((
                        row.get::<_, Option<String>>(0)?,
                        row.get::<_, Option<String>>(1)?,
                    ))
                },
            )
            .unwrap()
        };
        assert_eq!(row(SESSION), (Some("session_reset".to_owned()), None));
        assert_eq!(row(NEXT), (None, Some(SESSION.to_owned())));
        // The next message of the conversation goes on in the new chat.
        let again = store
            .open_channel_session(&open_for("20260101_140000_aaaaaa", ROUTE, &text))
            .unwrap();
        assert_eq!(again.id.as_str(), NEXT);
    }

    /// `switch_session` of Hermes: the old chat ends, the other one goes on, and an old read changes nothing.
    #[test]
    fn a_switch_leads_the_route_to_a_chat_that_ended() {
        const TARGET: &str = "20260101_110000_bbbbbb";
        let (_folder, mut store) = home();
        store
            .open_channel_session(&open_for(SESSION, ROUTE, &entry(false, None)))
            .unwrap();
        let conn = rusqlite::Connection::open(store.path()).unwrap();
        conn.execute(
            "INSERT INTO sessions (id, source, session_key, started_at, ended_at, end_reason)
             VALUES (?, 'telegram', 'older', 1, 2, 'session_reset')",
            [TARGET],
        )
        .unwrap();
        let text = entry(false, None).replace(SESSION, TARGET);
        let to = open_for(TARGET, ROUTE, &text);
        let other = SessionId::new("20260101_100000_cccccc").unwrap();
        assert_eq!(store.switch_channel_session(&to, &other).unwrap(), None);
        let old = SessionId::new(SESSION).unwrap();
        let switched = store.switch_channel_session(&to, &old).unwrap().unwrap();
        assert_eq!((switched.id.as_str(), switched.created), (TARGET, false));
        let row = |id: &str| {
            let sql = "SELECT end_reason, session_key FROM sessions WHERE id = ?";
            let read = |row: &rusqlite::Row<'_>| {
                Ok((row.get::<_, Option<String>>(0)?, row.get::<_, String>(1)?))
            };
            conn.query_row(sql, [id], read).unwrap()
        };
        assert_eq!(
            row(SESSION),
            (Some("session_switch".to_owned()), ROUTE.to_owned())
        );
        assert_eq!(row(TARGET), (None, ROUTE.to_owned()));
        let again = store
            .open_channel_session(&open_for("20260101_140000_aaaaaa", ROUTE, &text))
            .unwrap();
        assert_eq!(again.id.as_str(), TARGET);
    }
}
