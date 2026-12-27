//! The `state.db` of one profile, as the repair of all profiles uses it.
//!
//! The rules and the texts are those of `persistence/sqlite/admin/profile_repair.py` of Hermes (MIT, see
//! `test-kit/HERMES-LICENSE`).

use std::{
    collections::{BTreeSet, HashSet},
    path::{Path, PathBuf},
};

use ferrmes_types::{Json, JsonObject};
use rusqlite::{
    Connection, OptionalExtension, Row, named_params,
    types::{Value, ValueRef},
};

use super::keys::{key_profile, namespace};
use crate::{
    Store, StoreError, StoreOptions,
    hermes_format::is_whitespace,
    store::reader::{ReadOptions, Reader},
};

pub(super) const POLICY: &str = "gateway.local_policy.v1:";
pub(super) const API_BINDING: &str = "gateway.api.binding.v1.";
pub(super) const TOPICS: &str = "telegram_dm_topic_bindings";

/// Each piece of work opens the file and closes it again. A file that is missing reads as an empty one.
#[derive(Debug)]
pub(super) struct ProfileStore {
    pub(super) path: PathBuf,
    options: StoreOptions,
    is_read_only: bool,
}

/// The chats whose key, label, parent and file do not name the same profile. A chat can be in more than one list.
#[derive(Debug, Default)]
pub(super) struct Crossed {
    pub(super) mislabelled: Vec<Mislabelled>,
    pub(super) foreign: Vec<Foreign>,
    pub(super) children: Vec<Child>,
}

#[derive(Debug)]
pub(super) struct Mislabelled {
    pub(super) id: String,
    pub(super) session_key: String,
    pub(super) label: String,
    pub(super) key_profile: String,
}

/// A chat with the key of another profile than the one of the file.
#[derive(Debug)]
pub(super) struct Foreign {
    pub(super) id: String,
    pub(super) session_key: String,
    pub(super) key_profile: String,
    pub(super) messages: i64,
    pub(super) parent: Option<String>,
    /// The gateway has a record of work for it, and the record cannot move.
    pub(super) is_ledgered: bool,
}

/// A chat whose parent has the key of another profile.
#[derive(Debug)]
pub(super) struct Child {
    pub(super) id: String,
    pub(super) key_profile: String,
    pub(super) parent: String,
    pub(super) parent_profile: String,
}

/// A row of `gateway_routing`.
#[derive(Clone, Debug)]
pub(super) struct Route {
    pub(super) scope: String,
    pub(super) session_key: String,
    pub(super) entry: Value,
    pub(super) updated_at: Value,
}

impl Route {
    const COLUMNS: &str = "scope, session_key, entry_json, updated_at";

    fn from_row(row: &Row<'_>) -> rusqlite::Result<Self> {
        Ok(Self {
            scope: row.get(0)?,
            session_key: row.get(1)?,
            entry: row.get(2)?,
            updated_at: row.get(3)?,
        })
    }
}

/// A Telegram topic with the label of the default profile and the key of another one.
#[derive(Clone, Debug)]
pub(super) struct Topic {
    pub(super) chat: String,
    pub(super) thread: String,
    pub(super) session_key: String,
    pub(super) key_profile: String,
}

impl ProfileStore {
    pub(super) fn new(home: &Path, options: StoreOptions, is_read_only: bool) -> Self {
        Self {
            path: home.join("state.db"),
            options,
            is_read_only,
        }
    }

    /// Nothing opens the file here, because an open would make it.
    fn is_absent(&self) -> bool {
        self.is_read_only && !self.path.exists()
    }

    pub(super) fn open(&self) -> Result<Store, StoreError> {
        Store::open(&self.path, self.options.clone())
    }

    pub(super) fn read<T: Default>(
        &self,
        work: impl FnMut(&Connection) -> Result<T, StoreError>,
    ) -> Result<T, StoreError> {
        if self.is_absent() {
            return Ok(T::default());
        }
        if self.is_read_only {
            Reader::open(&self.path, &self.options, ReadOptions::default())?.read(work)
        } else {
            self.open()?.read(work)
        }
    }

    pub(super) fn crossed_chats(&self, owner: &str) -> Result<Crossed, StoreError> {
        self.read(|conn| {
            let ledgered = ledgered_chats(conn)?;
            let mut crossed = Crossed::default();
            let mut statement = conn.prepare(
                "SELECT s.id, s.session_key, s.profile_name, s.parent_session_id, s.message_count,
                     p.session_key AS parent_session_key
                 FROM sessions s LEFT JOIN sessions p ON p.id = s.parent_session_id
                 WHERE s.session_key LIKE 'agent:%' ORDER BY s.started_at, s.id",
            )?;
            let mut rows = statement.query([])?;
            while let Some(row) = rows.next()? {
                crossed.add(row, owner, &ledgered)?;
            }
            Ok(crossed)
        })
    }

    pub(super) fn routes(&self) -> Result<Vec<Route>, StoreError> {
        self.read(|conn| {
            let sql = format!(
                "SELECT {} FROM gateway_routing ORDER BY scope, session_key",
                Route::COLUMNS
            );
            let mut statement = conn.prepare(&sql)?;
            let routes = statement.query_map([], Route::from_row)?;
            Ok(routes.collect::<rusqlite::Result<_>>()?)
        })
    }

    /// The row of the first key that has one.
    pub(super) fn route(&self, scope: &str, keys: &[String]) -> Result<Option<Route>, StoreError> {
        self.read(|conn| {
            let sql = format!(
                "SELECT {} FROM gateway_routing WHERE scope = ? AND session_key = ?",
                Route::COLUMNS
            );
            let mut statement = conn.prepare(&sql)?;
            for key in keys {
                let route = statement
                    .query_row([scope, key], Route::from_row)
                    .optional()?;
                if route.is_some() {
                    return Ok(route);
                }
            }
            Ok(None)
        })
    }

    pub(super) fn topics(&self) -> Result<Vec<Topic>, StoreError> {
        self.read(|conn| {
            // The columns of a missing table are none.
            if !columns_of(conn, TOPICS)?
                .iter()
                .any(|name| name == "profile_name")
            {
                return Ok(Vec::new());
            }
            let mut statement = conn.prepare(
                "SELECT chat_id, thread_id, session_key FROM telegram_dm_topic_bindings
                 WHERE profile_name = 'default' ORDER BY chat_id, thread_id",
            )?;
            let mut rows = statement.query([])?;
            let mut topics = Vec::new();
            while let Some(row) = rows.next()? {
                let Some(session_key) = text(row, "session_key")? else {
                    continue;
                };
                if let Some(profile) = key_profile(&session_key).filter(|name| *name != "default") {
                    topics.push(Topic {
                        chat: row.get("chat_id")?,
                        thread: row.get("thread_id")?,
                        key_profile: profile.to_owned(),
                        session_key,
                    });
                }
            }
            Ok(topics)
        })
    }

    pub(super) fn message_count(&self, chat: &str) -> Result<usize, StoreError> {
        self.read(|conn| {
            let sql = "SELECT COUNT(*) FROM messages WHERE session_id = ?";
            Ok(conn.query_one(sql, [chat], |row| row.get(0))?)
        })
    }

    /// The chats with a key of this profile whose receipt still has the key of the default one.
    pub(super) fn stale_receipts(&self, profile: &str) -> Result<BTreeSet<String>, StoreError> {
        let namespace = format!("{}:", namespace(profile));
        self.read(|conn| {
            let mut statement = conn.prepare(
                "SELECT s.id, m.value AS receipt FROM state_meta m
                 JOIN sessions s ON m.key IN (:policy || s.id, :binding || s.id)
                 WHERE substr(s.session_key, 1, length(:namespace)) = :namespace",
            )?;
            let mut rows = statement.query(named_params! {
                ":policy": POLICY, ":binding": API_BINDING, ":namespace": namespace,
            })?;
            let mut chats = BTreeSet::new();
            while let Some(row) = rows.next()? {
                let receipt = object(text(row, "receipt")?.as_deref());
                let route = receipt
                    .as_ref()
                    .and_then(|receipt| legacy_tail(receipt, "route"));
                if route.is_some() {
                    chats.insert(row.get("id")?);
                }
            }
            Ok(chats)
        })
    }

    /// The profiles that have a chat in this place.
    pub(super) fn profiles_of_place(
        &self,
        platform: &str,
        place: &str,
    ) -> Result<BTreeSet<String>, StoreError> {
        self.read(|conn| {
            let mut statement = conn.prepare(
                "SELECT DISTINCT session_key FROM sessions
                 WHERE source = ? AND chat_id = ? AND session_key LIKE 'agent:%'",
            )?;
            let mut rows = statement.query([platform, place])?;
            let mut profiles = BTreeSet::new();
            while let Some(row) = rows.next()? {
                let key = text(row, "session_key")?;
                profiles.extend(key.as_deref().and_then(key_profile).map(str::to_owned));
            }
            Ok(profiles)
        })
    }
}

impl Crossed {
    fn add(
        &mut self,
        row: &Row<'_>,
        owner: &str,
        ledgered: &HashSet<String>,
    ) -> Result<(), StoreError> {
        let id: String = row.get("id")?;
        let Some(session_key) = text(row, "session_key")? else {
            return Ok(());
        };
        let Some(profile) = key_profile(&session_key) else {
            return Ok(());
        };
        let label = text(row, "profile_name")?.unwrap_or_default();
        let label = label.trim_matches(is_whitespace);
        if !label.is_empty() && label != profile {
            self.mislabelled.push(Mislabelled {
                id: id.clone(),
                session_key: session_key.clone(),
                label: label.to_owned(),
                key_profile: profile.to_owned(),
            });
        }
        let parent = text(row, "parent_session_id")?;
        let parent_key = text(row, "parent_session_key")?;
        let parent_profile = parent_key.as_deref().and_then(key_profile);
        if let (Some(parent), Some(parent_profile)) = (&parent, parent_profile)
            && parent_profile != profile
        {
            self.children.push(Child {
                id: id.clone(),
                key_profile: profile.to_owned(),
                parent: parent.clone(),
                parent_profile: parent_profile.to_owned(),
            });
        }
        if profile != owner {
            self.foreign.push(Foreign {
                key_profile: profile.to_owned(),
                messages: row.get::<_, Option<i64>>("message_count")?.unwrap_or(0),
                parent,
                is_ledgered: ledgered.contains(&id),
                id,
                session_key,
            });
        }
        Ok(())
    }
}

/// The value of a text column. Bytes are no text for Hermes either.
pub(super) fn text(row: &Row<'_>, name: &str) -> rusqlite::Result<Option<String>> {
    match row.get_ref(name)? {
        ValueRef::Text(_) => row.get(name),
        _ => Ok(None),
    }
}

/// The object in a cell. Another text is none.
pub(super) fn object(cell: Option<&str>) -> Option<JsonObject> {
    Json::parse(cell?).ok()?.to_object()
}

/// The part of a key behind the namespace of the default profile.
pub(super) fn legacy_tail(members: &JsonObject, name: &str) -> Option<String> {
    let key = members.get(name)?.to_text()?;
    let key = key.as_str().ok()?;
    Some(key.strip_prefix(super::keys::LEGACY)?.to_owned())
}

pub(super) fn columns_of(conn: &Connection, table: &str) -> rusqlite::Result<Vec<String>> {
    conn.prepare("SELECT name FROM pragma_table_info(?)")?
        .query_map([table], |row| row.get(0))?
        .collect()
}

/// The chats for which the gateway has a record of work. An older file has no such table.
pub(super) fn ledgered_chats(conn: &Connection) -> rusqlite::Result<HashSet<String>> {
    let mut chats = HashSet::new();
    for (table, column) in [
        ("session_admissions", "target_session_id"),
        ("worker_executions", "session_id"),
    ] {
        if conn.table_exists(None, table)? {
            let sql = format!("SELECT DISTINCT {column} FROM {table}");
            let mut statement = conn.prepare(&sql)?;
            for chat in statement.query_map([], |row| row.get::<_, Option<String>>(0))? {
                chats.extend(chat?);
            }
        }
    }
    Ok(chats)
}
