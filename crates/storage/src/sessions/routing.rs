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
use crate::{Reader, Store, StoreError, files::folder_of};

/// How long a sweep fence keeps a route out. `RETRY_HORIZON_S` in Hermes.
const FENCE_HORIZON_SECS: f64 = 7.0 * 86_400.0;
/// A route retired in the shared index, beside the session marker. `ROUTE_FENCE_PREFIX` in Hermes.
const ROUTE_FENCE_PREFIX: &str = "gateway.retired_route.v1.";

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
            upsert_route(tx, route, scope, entry_json, updated_at)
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
    /// there. A deleted chat id is not used again.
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
        self.read(|conn| routing_entry(conn, route, scope, &home))
    }
}

fn routing_entry(
    conn: &rusqlite::Connection,
    route: &str,
    scope: &str,
    home: &Path,
) -> Result<Option<RoutingEntry>, StoreError> {
    if let Some(entry) = route_row(conn, route, scope)? {
        return Ok(Some(entry));
    }
    if scope != sessions_scope(home) {
        return Ok(None);
    }
    legacy_entry(conn, route, scope, &sessions_file(home))
}

fn open_channel(
    tx: &Transaction<'_>,
    open: &ChannelOpen,
    home: &Path,
    profile: Option<&str>,
) -> Result<OpenedChannel, StoreError> {
    let stored = routing_entry(tx, &open.route_key, &open.scope, home)?;
    if let Some(entry) = stored.as_ref()
        && let Some(id) = session_id_of(&entry.entry_json)
        && live_session(tx, &id)?
    {
        if route_row(tx, &open.route_key, &open.scope)?.is_none() {
            insert_route(
                tx,
                &open.route_key,
                &open.scope,
                &entry.entry_json,
                open.updated_at,
            )?;
        }
        return opened_from_row(tx, &id, &entry.entry_json, &open.scope, false);
    }
    // An ended row is not reused. The caller starts the next chat, and the old one stays ended.
    let heal = match stored.as_ref() {
        Some(entry)
            if !route_is_retired(tx, &open.route_key, &entry.entry_json, open.updated_at)? =>
        {
            match session_id_of(&entry.entry_json) {
                Some(id) if !session_exists(tx, &id)? => Some((id, entry.entry_json.clone())),
                _ => None,
            }
        }
        _ => None,
    };
    let (id_text, entry_json) =
        heal.unwrap_or_else(|| (open.id.as_str().to_owned(), open.entry_json.clone()));
    let id = SessionId::new(id_text)
        .map_err(|_| StoreError::NotWritable("a channel session needs a session id".to_owned()))?;
    if session_exists(tx, id.as_str())? {
        return Err(StoreError::NotWritable(
            "the chat is already there".to_owned(),
        ));
    }
    super::check_not_retired(tx, &id)?;
    let fields = fields_of(open, Some(entry_json.as_str()));
    tx.prepare_cached(CREATE)?.execute(named_params! {
        ":id": id.as_str(),
        ":source": fields.platform,
        ":user_id": fields.user_id,
        ":session_key": fields.route_key,
        ":chat_id": fields.chat_id,
        ":chat_type": fields.chat_type,
        ":thread_id": fields.thread_id,
        ":model": None::<String>,
        ":model_config": None::<String>,
        ":system_prompt_hash": None::<String>,
        ":parent": None::<String>,
        ":cwd": None::<String>,
        ":profile_name": profile,
        ":transport_profile": open.transport_profile,
        ":git_repo_root": None::<String>,
        ":origin_json": fields.origin_json,
        ":display_name": fields.display_name,
        ":started_at": open.updated_at,
    })?;
    upsert_route(
        tx,
        &open.route_key,
        &open.scope,
        &entry_json,
        open.updated_at,
    )?;
    opened_from_row(tx, id.as_str(), &entry_json, &open.scope, true)
}

struct Fields {
    platform: String,
    route_key: String,
    chat_type: Option<String>,
    chat_id: Option<String>,
    thread_id: Option<String>,
    user_id: Option<String>,
    display_name: Option<String>,
    origin_json: Option<String>,
}

fn fields_of(open: &ChannelOpen, entry_json: Option<&str>) -> Fields {
    let text = |name| entry_json.and_then(|entry| json_text(entry, name));
    let origin = |name| {
        entry_json.and_then(|entry| {
            let value: serde_json::Value = serde_json::from_str(entry).ok()?;
            value
                .pointer(&format!("/origin/{name}"))
                .and_then(serde_json::Value::as_str)
                .filter(|text| !text.is_empty())
                .map(str::to_owned)
        })
    };
    Fields {
        platform: text("platform")
            .or_else(|| origin("platform"))
            .unwrap_or_else(|| open.platform.as_str().to_owned()),
        route_key: text("session_key").unwrap_or_else(|| open.route_key.clone()),
        chat_type: text("chat_type")
            .or_else(|| origin("chat_type"))
            .or_else(|| open.chat_type.clone()),
        chat_id: origin("chat_id")
            .or_else(|| text("chat_id"))
            .or_else(|| open.chat_id.clone()),
        thread_id: origin("thread_id")
            .or_else(|| text("thread_id"))
            .or_else(|| open.thread_id.clone()),
        user_id: origin("user_id")
            .or_else(|| text("user_id"))
            .or_else(|| open.user_id.clone()),
        display_name: text("display_name").or_else(|| open.display_name.clone()),
        origin_json: entry_json
            .and_then(origin_text)
            .or_else(|| open.origin_json.clone()),
    }
}

fn opened_from_row(
    conn: &rusqlite::Connection,
    id: &str,
    entry_json: &str,
    scope: &str,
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
    let platform = source
        .filter(|text| !text.is_empty())
        .or_else(|| json_text(entry_json, "platform"))
        .unwrap_or_default();
    Ok(OpenedChannel {
        id: SessionId::new(id.to_owned()).map_err(|_| {
            StoreError::NotWritable("a channel session needs a session id".to_owned())
        })?,
        created,
        platform,
        chat_type,
        chat_id,
        thread_id,
        user_id,
        route_key: route_key.unwrap_or_default(),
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
) -> Result<(), StoreError> {
    if route.is_empty() || entry_json.is_empty() {
        return Ok(());
    }
    // `json_extract` raises on text that is not JSON, also behind `AND`, so each read sits in `json_valid`.
    tx.prepare_cached(
        "INSERT INTO gateway_routing (scope, session_key, entry_json, updated_at)
         SELECT :scope, :key, :entry, :now WHERE NOT (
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
                                   WHERE s.id = json_extract(:entry, '$.session_id')))))
         ON CONFLICT(scope, session_key) DO UPDATE SET
             entry_json = excluded.entry_json,
             updated_at = excluded.updated_at",
    )?
    .execute(named_params! {
        ":scope": scope,
        ":key": route,
        ":entry": entry_json,
        ":now": updated_at,
        ":ns": route_namespace(route),
        ":horizon": FENCE_HORIZON_SECS,
        ":retired_prefix": RETIRED_PREFIX,
        ":fence_prefix": ROUTE_FENCE_PREFIX,
    })?;
    Ok(())
}

fn insert_route(
    tx: &Transaction<'_>,
    route: &str,
    scope: &str,
    entry_json: &str,
    updated_at: f64,
) -> Result<(), StoreError> {
    tx.prepare_cached(
        "INSERT INTO gateway_routing (scope, session_key, entry_json, updated_at)
         VALUES (?, ?, ?, ?)
         ON CONFLICT(scope, session_key) DO NOTHING",
    )?
    .execute((scope, route, entry_json, updated_at))?;
    Ok(())
}

fn route_is_retired(
    conn: &rusqlite::Connection,
    route: &str,
    entry_json: &str,
    now: f64,
) -> Result<bool, StoreError> {
    let retired = conn
        .prepare_cached(
            "SELECT (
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
                                      WHERE s.id = json_extract(:entry, '$.session_id')))))",
        )?
        .query_row(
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
    let live = conn
        .prepare_cached("SELECT 1 FROM sessions WHERE id = ? AND ended_at IS NULL")?
        .exists([id])?;
    Ok(live)
}

fn session_exists(conn: &rusqlite::Connection, id: &str) -> Result<bool, StoreError> {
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

fn origin_text(entry: &str) -> Option<String> {
    let value = ferrmes_types::Json::parse(entry).ok()?;
    let origin = value.get("origin")?;
    if origin.is_null() {
        return None;
    }
    Some(origin.as_str().to_owned())
}

fn sessions_file(home: &Path) -> PathBuf {
    home.join("sessions").join("sessions.json")
}

/// `Path.resolve` of the sessions folder: the scope Hermes writes on each route of this home.
fn sessions_scope(home: &Path) -> String {
    let dir = home.join("sessions");
    dir.canonicalize()
        .or_else(|_| std::path::absolute(&dir))
        .unwrap_or(dir)
        .to_string_lossy()
        .into_owned()
}

fn legacy_entry(
    conn: &rusqlite::Connection,
    route: &str,
    scope: &str,
    path: &Path,
) -> Result<Option<RoutingEntry>, StoreError> {
    if route.starts_with('_') || !path.exists() {
        return Ok(None);
    }
    // Hermes logs a file it cannot read and goes on. One route read must not fail for that.
    let Ok(text) = fs::read_to_string(path) else {
        return Ok(None);
    };
    let text = text.strip_prefix('\u{feff}').unwrap_or(&text);
    let text = text.replace("\r\n", "\n").replace('\r', "\n");
    // A damaged list is not a route. Hermes logs it and goes on, so a read still answers.
    let Ok(list) = serde_json::from_str::<serde_json::Value>(&text) else {
        return Ok(None);
    };
    let Some(entry) = list.get(route).filter(|entry| entry.is_object()) else {
        return Ok(None);
    };
    let Some(session_id) = entry.get("session_id").and_then(serde_json::Value::as_str) else {
        return Ok(None);
    };
    let probe = format!(
        r#"{{"session_id":{}}}"#,
        serde_json::to_string(session_id).unwrap_or_default()
    );
    if route_is_retired(conn, route, &probe, 0.0)? {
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
        let mut request = open_for("fresh-id", ROUTE, &text);
        request.scope = scope.clone();
        request.user_id = Some("not-the-file".to_owned());
        let opened = store.open_channel_session(&request).unwrap();
        assert!(opened.created);
        assert_eq!(opened.id.as_str(), SESSION);
        assert_eq!(opened.platform, "telegram");
        assert_eq!(opened.chat_type.as_deref(), Some("group"));
        assert_eq!(opened.chat_id.as_deref(), Some("42"));
        assert_eq!(opened.thread_id.as_deref(), Some("9"));
        assert_eq!(opened.user_id.as_deref(), Some("7"));
        assert_eq!(opened.route_key, ROUTE);
        assert_eq!(opened.yolo, Some(true));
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
        let conn = rusqlite::Connection::open(store.path()).unwrap();
        conn.execute(
            "INSERT INTO state_meta (key, value) VALUES (?1, '{\"retired_at\":1}')",
            ("gateway.retired_route.v1.work:gone",),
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
                "agent:work:telegram:dm:1",
                SCOPE,
                r#"{"session_id":"gone","platform":"telegram"}"#,
                UPDATED,
            )
            .unwrap();
        store
            .upsert_routing_entry(
                "agent:main:telegram:dm:kept",
                SCOPE,
                r#"{"session_id":"kept","platform":"telegram"}"#,
                UPDATED,
            )
            .unwrap();
        let after = rows(&store);
        assert!(
            after
                .iter()
                .all(|(_, key, _)| key != "agent:work:telegram:dm:1")
        );
        assert!(
            after
                .iter()
                .any(|(_, key, text)| key == "agent:main:telegram:dm:kept" && text.contains("kept"))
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
        assert!(!store.delete_routing_entry("missing", SCOPE).unwrap());
        assert!(store.delete_routing_entry(ROUTE, SCOPE).unwrap());
        assert_eq!(
            rows(&store),
            vec![(
                SCOPE.to_owned(),
                OTHER.to_owned(),
                r#"{"session_id":"keep"}"#.to_owned()
            )]
        );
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
        let refused = open_for("retired-chat", "agent:main:telegram:dm:retired", &text);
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
        let mut no_route = open_for("unused-chat", OTHER, &text);
        no_route.route_key.clear();
        let error = store.open_channel_session(&no_route).unwrap_err();
        assert!(matches!(error, StoreError::NotWritable(_)));
        let mut no_text = open_for("unused-chat", "agent:main:telegram:dm:empty", &text);
        no_text.entry_json.clear();
        let error = store.open_channel_session(&no_text).unwrap_err();
        assert!(matches!(error, StoreError::NotWritable(_)));
        let extra: i64 = conn
            .query_row(
                "SELECT COUNT(*) FROM sessions WHERE id = 'unused-chat'",
                [],
                |row| row.get(0),
            )
            .unwrap();
        assert_eq!(extra, 0);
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

    #[test]
    fn route_namespace_matches_hermes() {
        assert_eq!(route_namespace("agent:main:telegram:dm:1"), "main");
        assert_eq!(route_namespace("agent:work:telegram:dm:1"), "work");
        assert_eq!(route_namespace("telegram:dm:1"), "main");
        assert_eq!(route_namespace("agent:"), "main");
    }
}
