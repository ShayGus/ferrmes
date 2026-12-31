//! The topics of a direct Telegram chat, and the chat of each topic.
//!
//! The tables, the statements and the order of their writes are from Hermes Agent v1.0.8,
//! copyright 2025 Nous Research, MIT (`test-kit/HERMES-LICENSE`):
//! `persistence/sqlite/gateway/routing.py` and `persistence/sqlite/gateway/_routes.py`.

use ferrmes_types::{SessionId, Timestamp};
use rusqlite::{Connection, OptionalExtension, Transaction, named_params};

use super::{compression::tip, local::WAIT, routing::DELEGATE_CHILD_SQL};
use crate::{Reader, Store, StoreError};

const TABLES: &str = include_str!("../recovery/topics.sql");
const MODE: &str = "telegram_dm_topic_mode";
const BINDINGS: &str = "telegram_dm_topic_bindings";
const MODE_COLUMNS: &str = "chat_id, user_id, enabled, activated_at, updated_at, has_topics_enabled, \
    allows_users_to_create_topics, capability_checked_at, intro_message_id, pinned_message_id";
const BINDING_COLUMNS: &str =
    "chat_id, thread_id, user_id, session_key, session_id, managed_mode, linked_at, updated_at";
/// `PREVIEW_MAX_CHARS` in Hermes.
const PREVIEW_CHARS: usize = 60;
/// Stands between the start and the end of a long text (`SKILL_EXCERPT_JOINT` in Hermes).
const JOINT: char = '\u{1e}';

/// One topic of a direct chat with a bot. `profile` is the name that Hermes gives the bot, `default` for the only one.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Topic {
    pub profile: String,
    pub chat: String,
    pub thread: String,
}

/// Who writes in a topic, and the chat that gets the messages.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TopicOwner {
    pub user: String,
    pub route: String,
    pub session: SessionId,
    /// A person chose the chat, and it is not the one that the topic started with.
    pub is_restored: bool,
}

/// What a write of the chat of a topic did.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Bound {
    Done,
    /// The topic has another chat than the caller read.
    Changed,
    /// Another topic has the chat.
    Elsewhere,
}

/// The chat of a topic, after the newest compression of it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TopicTarget {
    pub stored: String,
    pub newest: String,
    pub is_there: bool,
    /// The chat belongs to a subagent.
    pub is_delegate: bool,
}

/// A chat on Telegram that no topic has.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct UnlinkedChat {
    pub id: String,
    pub title: Option<String>,
    pub preview: String,
}

impl Store {
    /// Brings the tables of an older Hermes to the form of version 3. A file without the tables stays as it is.
    ///
    /// # Errors
    ///
    /// If the file does not work.
    pub fn update_topics(&mut self) -> Result<(), StoreError> {
        self.write_for(WAIT, |tx| {
            if is_old(tx, MODE)? || is_old(tx, BINDINGS)? {
                make_tables(tx)?;
            }
            Ok(())
        })
    }

    /// Makes each topic of a direct chat a chat of its own. `has_topics` and `users_may_create` are what Telegram says
    /// about the bot, or `None` if it did not answer.
    ///
    /// # Errors
    ///
    /// If the file does not work.
    pub fn enable_topics(
        &mut self,
        profile: &str,
        chat: &str,
        user: &str,
        has_topics: Option<bool>,
        users_may_create: Option<bool>,
    ) -> Result<(), StoreError> {
        self.write_for(WAIT, |tx| {
            make_tables(tx)?;
            tx.prepare_cached(
                "INSERT INTO telegram_dm_topic_mode (
                    profile_name, chat_id, user_id, enabled, activated_at, updated_at,
                    has_topics_enabled, allows_users_to_create_topics, capability_checked_at
                ) VALUES (:profile, :chat, :user, 1, :now, :now, :has_topics, :may_create, :now)
                ON CONFLICT(profile_name, chat_id) DO UPDATE SET
                    user_id = excluded.user_id,
                    enabled = 1,
                    updated_at = excluded.updated_at,
                    has_topics_enabled = excluded.has_topics_enabled,
                    allows_users_to_create_topics = excluded.allows_users_to_create_topics,
                    capability_checked_at = excluded.capability_checked_at",
            )?
            .execute(named_params! {
                ":profile": profile,
                ":chat": chat,
                ":user": user,
                ":now": Timestamp::now().as_secs_f64(),
                ":has_topics": has_topics,
                ":may_create": users_may_create,
            })?;
            Ok(())
        })
    }

    /// Makes a direct chat one chat again, and forgets the chat of each topic.
    ///
    /// # Errors
    ///
    /// If the file does not work.
    pub fn disable_topics(&mut self, profile: &str, chat: &str) -> Result<(), StoreError> {
        self.write_for(WAIT, |tx| {
            turn_off(tx, profile, chat)?;
            if is_ready(tx, BINDINGS)? {
                tx.prepare_cached(
                    "DELETE FROM telegram_dm_topic_bindings WHERE profile_name = ? AND chat_id = ?",
                )?
                .execute([profile, chat])?;
            }
            Ok(())
        })
    }

    /// Forgets the chat of a topic. Without a topic the direct chat is one chat again. Returns whether the topic had one.
    ///
    /// # Errors
    ///
    /// If the file does not work.
    pub fn unbind_topic(&mut self, topic: &Topic) -> Result<bool, StoreError> {
        let Topic {
            profile,
            chat,
            thread,
        } = topic;
        self.write_for(WAIT, |tx| {
            if !is_ready(tx, BINDINGS)? {
                return Ok(false);
            }
            let removed = tx
                .prepare_cached(
                    "DELETE FROM telegram_dm_topic_bindings
                     WHERE profile_name = ? AND chat_id = ? AND thread_id = ?",
                )?
                .execute([profile, chat, thread])?;
            if removed == 0 {
                return Ok(false);
            }
            let has_more = tx
                .prepare_cached(
                    "SELECT 1 FROM telegram_dm_topic_bindings WHERE profile_name = ? AND chat_id = ?",
                )?
                .exists([profile, chat])?;
            if !has_more {
                turn_off(tx, profile, chat)?;
            }
            Ok(true)
        })
    }

    /// Gives a topic a chat. With `expected`, only while the topic still has that chat.
    ///
    /// # Errors
    ///
    /// If there is no such chat, or if the file does not work.
    pub fn bind_topic(
        &mut self,
        topic: &Topic,
        owner: &TopicOwner,
        expected: Option<&str>,
    ) -> Result<Bound, StoreError> {
        let here = (&*topic.profile, &*topic.chat, &*topic.thread);
        self.write_for(WAIT, |tx| {
            make_tables(tx)?;
            if expected.is_some() && session_of(tx, topic)?.as_deref() != expected {
                return Ok(Bound::Changed);
            }
            let linked = topic_of(tx, owner.session.as_str())?;
            if linked.is_some_and(|other| (&*other.profile, &*other.chat, &*other.thread) != here) {
                return Ok(Bound::Elsewhere);
            }
            if !super::routing::session_exists(tx, owner.session.as_str())? {
                return Err(StoreError::NoSession(owner.session.clone()));
            }
            tx.prepare_cached(
                "INSERT INTO telegram_dm_topic_bindings (
                    profile_name, chat_id, thread_id, user_id, session_key, session_id,
                    managed_mode, linked_at, updated_at
                ) VALUES (:profile, :chat, :thread, :user, :route, :session, :mode, :now, :now)
                ON CONFLICT(profile_name, chat_id, thread_id) DO UPDATE SET
                    user_id = excluded.user_id,
                    session_key = excluded.session_key,
                    session_id = excluded.session_id,
                    managed_mode = excluded.managed_mode,
                    updated_at = excluded.updated_at",
            )?
            .execute(named_params! {
                ":profile": here.0,
                ":chat": here.1,
                ":thread": here.2,
                ":user": owner.user,
                ":route": owner.route,
                ":session": owner.session.as_str(),
                ":mode": if owner.is_restored { "restored" } else { "auto" },
                ":now": Timestamp::now().as_secs_f64(),
            })?;
            Ok(Bound::Done)
        })
    }
}

impl Reader {
    /// Whether an older Hermes left tables that [`Store::update_topics`] must change first. Until then they count as empty.
    ///
    /// # Errors
    ///
    /// If the file does not work.
    pub fn has_old_topics(&self) -> Result<bool, StoreError> {
        self.read(|conn| Ok(is_old(conn, MODE)? || is_old(conn, BINDINGS)?))
    }

    /// Whether each topic of this direct chat is a chat of its own.
    ///
    /// # Errors
    ///
    /// If the file does not work.
    pub fn uses_topics(&self, profile: &str, chat: &str, user: &str) -> Result<bool, StoreError> {
        self.read(|conn| {
            if !is_ready(conn, MODE)? {
                return Ok(false);
            }
            let enabled: Option<bool> = conn
                .prepare_cached(
                    "SELECT enabled <> 0 FROM telegram_dm_topic_mode
                     WHERE profile_name = ? AND chat_id = ? AND user_id = ?",
                )?
                .query_row([profile, chat, user], |row| row.get(0))
                .optional()?;
            Ok(enabled.unwrap_or(false))
        })
    }

    /// The chat of a topic. `None`: the topic has none yet.
    ///
    /// # Errors
    ///
    /// If the file does not work.
    pub fn topic_target(&self, topic: &Topic) -> Result<Option<TopicTarget>, StoreError> {
        self.read(|conn| {
            let Some(stored) = session_of(conn, topic)?.filter(|id| !id.is_empty()) else {
                return Ok(None);
            };
            let newest = match SessionId::new(stored.clone()) {
                Ok(id) => tip(conn, &id)?.to_string(),
                Err(_) => stored.clone(),
            };
            let sql = format!("SELECT {DELEGATE_CHILD_SQL} FROM sessions s WHERE s.id = ?");
            let is_delegate: Option<bool> = conn
                .prepare_cached(&sql)?
                .query_row([&newest], |row| row.get(0))
                .optional()?;
            Ok(Some(TopicTarget {
                stored,
                newest,
                is_there: is_delegate.is_some(),
                is_delegate: is_delegate.unwrap_or(false),
            }))
        })
    }

    /// The topic where this person wrote last.
    ///
    /// # Errors
    ///
    /// If the file does not work.
    pub fn newest_topic(
        &self,
        profile: &str,
        chat: &str,
        user: &str,
    ) -> Result<Option<String>, StoreError> {
        self.read(|conn| {
            if !is_ready(conn, BINDINGS)? {
                return Ok(None);
            }
            let thread = conn
                .prepare_cached(
                    "SELECT thread_id FROM telegram_dm_topic_bindings
                     WHERE profile_name = ? AND chat_id = ? AND user_id = ? ORDER BY updated_at DESC LIMIT 1",
                )?
                .query_row([profile, chat, user], |row| row.get(0))
                .optional()?;
            Ok(thread)
        })
    }

    /// The topic that has this chat.
    ///
    /// # Errors
    ///
    /// If the file does not work.
    pub fn topic_of_session(&self, session: &str) -> Result<Option<Topic>, StoreError> {
        self.read(|conn| topic_of(conn, session))
    }

    /// The chats of this person on Telegram that no topic has, the newest first.
    ///
    /// # Errors
    ///
    /// If the file does not work.
    pub fn unlinked_chats(
        &self,
        profile: &str,
        user: &str,
        limit: u32,
    ) -> Result<Vec<UnlinkedChat>, StoreError> {
        const SCOPE: &str = "AND COALESCE(NULLIF(TRIM(s.profile_name), ''), 'default') = :profile
            AND NOT EXISTS (SELECT 1 FROM telegram_dm_topic_bindings b WHERE b.session_id = s.id)";
        self.read(|conn| {
            // Before the first topic, Hermes also shows the chats of the other bots.
            let scope = if is_ready(conn, BINDINGS)? {
                SCOPE
            } else {
                "AND :profile IS NOT NULL"
            };
            let sql = include_str!("unlinked.sql").replace("/*scope*/", scope);
            let mut query = conn.prepare(&sql)?;
            let chats = query.query_map(
                named_params! { ":user": user, ":profile": profile, ":limit": limit },
                |row| {
                    Ok(UnlinkedChat {
                        id: row.get(0)?,
                        title: row.get(1)?,
                        preview: preview(&row.get::<_, String>(2)?),
                    })
                },
            )?;
            Ok(chats.collect::<rusqlite::Result<_>>()?)
        })
    }
}

fn preview(text: &str) -> String {
    // Python also strips the four separators, and `trim` does not.
    let is_space = |c: char| c.is_whitespace() || ('\u{1c}'..='\u{1f}').contains(&c);
    let text = text.trim_matches(is_space).replace(['\n', '\r'], " ");
    let text = text.split(JOINT).next().unwrap_or_default();
    match text.char_indices().nth(PREVIEW_CHARS) {
        Some((end, _)) => format!("{}...", &text[..end]),
        None => text.to_owned(),
    }
}

fn has_column(conn: &Connection, table: &str, column: &str) -> rusqlite::Result<bool> {
    conn.prepare_cached("SELECT 1 FROM pragma_table_info(?) WHERE name = ?")?
        .exists([table, column])
}

/// The table is there in the form of version 3.
fn is_ready(conn: &Connection, table: &str) -> rusqlite::Result<bool> {
    has_column(conn, table, "profile_name")
}

fn is_old(conn: &Connection, table: &str) -> rusqlite::Result<bool> {
    Ok(has_column(conn, table, "chat_id")? && !is_ready(conn, table)?)
}

fn make_tables(tx: &Transaction<'_>) -> rusqlite::Result<()> {
    // An older version had no `ON DELETE CASCADE`, so its table can name chats that are gone.
    let tables = [
        (MODE, MODE_COLUMNS, ""),
        (
            BINDINGS,
            BINDING_COLUMNS,
            " WHERE EXISTS (SELECT 1 FROM sessions s WHERE s.id = session_id)",
        ),
    ];
    let mut old = Vec::new();
    for (table, columns, live) in tables {
        if is_old(tx, table)? {
            tx.execute_batch(&format!(
                "DROP TABLE IF EXISTS {table}_new; ALTER TABLE {table} RENAME TO {table}_legacy;"
            ))?;
            old.push((table, columns, live));
        }
    }
    if !old.is_empty() {
        // The indexes go with the renamed table, and then the new one would get none.
        tx.execute_batch(
            "DROP INDEX IF EXISTS idx_telegram_dm_topic_bindings_session;
             DROP INDEX IF EXISTS idx_telegram_dm_topic_bindings_user;",
        )?;
    }
    tx.execute_batch(TABLES)?;
    for (table, columns, live) in old {
        tx.execute_batch(&format!(
            "INSERT INTO {table} (profile_name, {columns}) SELECT 'default', {columns} FROM {table}_legacy{live};
             DROP TABLE {table}_legacy;"
        ))?;
    }
    Ok(())
}

fn turn_off(tx: &Transaction<'_>, profile: &str, chat: &str) -> rusqlite::Result<()> {
    if is_ready(tx, MODE)? {
        tx.prepare_cached(
            "UPDATE telegram_dm_topic_mode SET enabled = 0, updated_at = ?
             WHERE profile_name = ? AND chat_id = ?",
        )?
        .execute((Timestamp::now().as_secs_f64(), profile, chat))?;
    }
    Ok(())
}

fn session_of(conn: &Connection, topic: &Topic) -> rusqlite::Result<Option<String>> {
    if !is_ready(conn, BINDINGS)? {
        return Ok(None);
    }
    conn.prepare_cached(
        "SELECT session_id FROM telegram_dm_topic_bindings
         WHERE profile_name = ? AND chat_id = ? AND thread_id = ?",
    )?
    .query_row([&topic.profile, &topic.chat, &topic.thread], |row| {
        row.get(0)
    })
    .optional()
}

fn topic_of(conn: &Connection, session: &str) -> Result<Option<Topic>, StoreError> {
    if !is_ready(conn, BINDINGS)? {
        return Ok(None);
    }
    let topic = conn
        .prepare_cached(
            "SELECT profile_name, chat_id, thread_id FROM telegram_dm_topic_bindings
             WHERE session_id = ?",
        )?
        .query_row([session], |row| {
            Ok(Topic {
                profile: row.get(0)?,
                chat: row.get(1)?,
                thread: row.get(2)?,
            })
        })
        .optional()?;
    Ok(topic)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::StoreOptions;

    const ROUTE: &str = "agent:main:telegram:dm:42:7";

    fn home() -> (tempfile::TempDir, Store) {
        let folder = tempfile::tempdir().unwrap();
        let options = StoreOptions {
            home: Some(folder.path().to_owned()),
            ..StoreOptions::default()
        };
        let store = Store::open(&folder.path().join("state.db"), options).unwrap();
        (folder, store)
    }

    fn sql(store: &Store, text: &str) {
        let conn = Connection::open(store.path()).unwrap();
        conn.execute_batch(text).unwrap();
    }

    fn add_chat(store: &Store, id: &str, title: &str, at: f64) {
        let conn = Connection::open(store.path()).unwrap();
        conn.execute(
            "INSERT INTO sessions (id, source, user_id, title, started_at, profile_name)
             VALUES (?, 'telegram', '9', ?, ?, 'default')",
            (id, title, at),
        )
        .unwrap();
    }

    fn topic(thread: &str) -> Topic {
        Topic {
            profile: "default".to_owned(),
            chat: "42".to_owned(),
            thread: thread.to_owned(),
        }
    }

    fn owner(session: &str) -> TopicOwner {
        TopicOwner {
            user: "9".to_owned(),
            route: ROUTE.to_owned(),
            session: SessionId::new(session).unwrap(),
            is_restored: false,
        }
    }

    fn uses(store: &Store, profile: &str, user: &str) -> bool {
        store
            .reader()
            .unwrap()
            .uses_topics(profile, "42", user)
            .unwrap()
    }

    fn stored(store: &Store, thread: &str) -> Option<String> {
        let target = store
            .reader()
            .unwrap()
            .topic_target(&topic(thread))
            .unwrap();
        target.map(|target| target.stored)
    }

    /// `/topic` and `/topic off`: `test_telegram_topic_mode.py` and `test_telegram_topic_profile_isolation.py` of Hermes.
    #[test]
    fn topics_are_on_for_one_person_and_one_bot_until_they_are_off() {
        let (_folder, mut store) = home();
        assert!(!uses(&store, "default", "9"));
        store.disable_topics("default", "42").unwrap();
        store
            .enable_topics("default", "42", "9", Some(true), None)
            .unwrap();
        assert!(uses(&store, "default", "9"));
        assert!(!uses(&store, "default", "8"));
        assert!(!uses(&store, "work", "9"));
        add_chat(&store, "one", "One", 1.0);
        assert_eq!(
            store.bind_topic(&topic("7"), &owner("one"), None).unwrap(),
            Bound::Done
        );
        store.disable_topics("default", "42").unwrap();
        assert!(!uses(&store, "default", "9"));
        assert_eq!(stored(&store, "7"), None);
    }

    /// `test_telegram_prune_stale_topic_binding.py` of Hermes.
    #[test]
    fn the_last_deleted_topic_makes_the_chat_one_chat_again() {
        let (_folder, mut store) = home();
        assert!(!store.unbind_topic(&topic("7")).unwrap());
        store
            .enable_topics("default", "42", "9", None, None)
            .unwrap();
        for (thread, id) in [("7", "one"), ("8", "two")] {
            add_chat(&store, id, id, 1.0);
            store.bind_topic(&topic(thread), &owner(id), None).unwrap();
        }
        assert!(store.unbind_topic(&topic("7")).unwrap());
        assert!(!store.unbind_topic(&topic("7")).unwrap());
        assert!(uses(&store, "default", "9"));
        assert!(store.unbind_topic(&topic("8")).unwrap());
        assert!(!uses(&store, "default", "9"));
    }

    /// `bind_topic` of Hermes: one chat has one topic, and an old read does not undo a newer write.
    #[test]
    fn a_topic_gets_only_a_free_chat_that_is_there() {
        let (_folder, mut store) = home();
        add_chat(&store, "one", "One", 1.0);
        add_chat(&store, "two", "Two", 2.0);
        store.bind_topic(&topic("7"), &owner("one"), None).unwrap();
        assert_eq!(
            store.bind_topic(&topic("8"), &owner("one"), None).unwrap(),
            Bound::Elsewhere
        );
        assert_eq!(
            store
                .bind_topic(&topic("7"), &owner("two"), Some("other"))
                .unwrap(),
            Bound::Changed
        );
        assert_eq!(stored(&store, "7").as_deref(), Some("one"));
        assert!(matches!(
            store.bind_topic(&topic("7"), &owner("gone"), None),
            Err(StoreError::NoSession(_))
        ));
        store
            .bind_topic(&topic("7"), &owner("two"), Some("one"))
            .unwrap();
        let reader = store.reader().unwrap();
        assert_eq!(stored(&store, "7").as_deref(), Some("two"));
        assert_eq!(reader.topic_of_session("two").unwrap(), Some(topic("7")));
        assert_eq!(reader.topic_of_session("one").unwrap(), None);
    }

    /// The lobby of a direct chat leads to the topic where the person wrote last (`_recover_telegram_lobby_thread_id`).
    #[test]
    fn the_newest_topic_of_the_person_is_found() {
        let (_folder, mut store) = home();
        let newest = |store: &Store| {
            let reader = store.reader().unwrap();
            reader.newest_topic("default", "42", "9").unwrap()
        };
        assert_eq!(newest(&store), None);
        for (thread, id) in [("7", "one"), ("8", "two"), ("9", "three")] {
            add_chat(&store, id, id, 1.0);
            store.bind_topic(&topic(thread), &owner(id), None).unwrap();
        }
        sql(
            &store,
            "UPDATE telegram_dm_topic_bindings SET updated_at = 5 WHERE thread_id = '7';
             UPDATE telegram_dm_topic_bindings SET updated_at = 9 WHERE thread_id = '8';
             UPDATE telegram_dm_topic_bindings SET updated_at = 20, user_id = '1' WHERE thread_id = '9';",
        );
        assert_eq!(newest(&store).as_deref(), Some("8"));
    }

    /// A topic whose chat was compressed goes on in its newest part, and a subagent's chat is told apart
    /// (`_hmwa_heal_telegram_topic_binding` of Hermes).
    #[test]
    fn a_topic_leads_to_the_newest_part_of_its_chat() {
        let (_folder, mut store) = home();
        add_chat(&store, "one", "One", 1.0);
        store.bind_topic(&topic("7"), &owner("one"), None).unwrap();
        sql(
            &store,
            "UPDATE sessions SET ended_at = 2, end_reason = 'compression' WHERE id = 'one';
             INSERT INTO sessions (id, source, parent_session_id, started_at) VALUES ('next', 'telegram', 'one', 2);",
        );
        let target = |store: &Store| store.reader().unwrap().topic_target(&topic("7")).unwrap();
        let mut wanted = TopicTarget {
            stored: "one".to_owned(),
            newest: "next".to_owned(),
            is_there: true,
            is_delegate: false,
        };
        assert_eq!(target(&store).as_ref(), Some(&wanted));
        sql(
            &store,
            r#"UPDATE sessions SET model_config = '{"_delegate_from":"boss"}' WHERE id = 'one';
               DELETE FROM sessions WHERE id = 'next';"#,
        );
        wanted.newest = "one".to_owned();
        wanted.is_delegate = true;
        assert_eq!(target(&store), Some(wanted));
    }

    /// `list_unlinked_telegram_sessions_for_user` of Hermes, also before the first topic.
    #[test]
    fn the_chats_without_a_topic_are_listed_with_their_first_message() {
        let (_folder, mut store) = home();
        add_chat(&store, "old", "Old", 1.0);
        add_chat(&store, "new", "New", 2.0);
        add_chat(&store, "work", "Work", 3.0);
        let long = "word ".repeat(20);
        sql(
            &store,
            &format!(
                "UPDATE sessions SET profile_name = 'work' WHERE id = 'work';
                 INSERT INTO sessions (id, source, user_id, started_at) VALUES ('cli', 'cli', '9', 5);
                 INSERT INTO messages (session_id, role, content, timestamp) VALUES
                     ('new', 'user', ' first
line ', 2), ('old', 'user', '{long}', 1);"
            ),
        );
        let list = |store: &Store| {
            let chats = store.reader().unwrap();
            let chats = chats.unlinked_chats("default", "9", 10).unwrap();
            chats
                .into_iter()
                .map(|chat| (chat.id, chat.title.unwrap_or_default(), chat.preview))
                .collect::<Vec<_>>()
        };
        let chat = |id: &str, title: &str, preview: &str| {
            (id.to_owned(), title.to_owned(), preview.to_owned())
        };
        let cut = format!("{}...", "word ".repeat(12));
        let old = chat("old", "Old", &cut);
        let new = chat("new", "New", "first line");
        assert_eq!(
            list(&store),
            [chat("work", "Work", ""), new.clone(), old.clone()]
        );
        store.bind_topic(&topic("7"), &owner("new"), None).unwrap();
        assert_eq!(list(&store), [old]);
        let reader = store.reader().unwrap();
        assert!(
            reader
                .unlinked_chats("default", "8", 10)
                .unwrap()
                .is_empty()
        );
        assert_eq!(reader.unlinked_chats("work", "9", 10).unwrap().len(), 1);
    }

    /// Tables of an older Hermes keep their rows, and a row of a deleted chat goes (`apply_telegram_topic_migration`).
    #[test]
    fn the_tables_of_an_older_hermes_are_brought_up_to_date() {
        let (_folder, mut store) = home();
        assert!(!store.reader().unwrap().has_old_topics().unwrap());
        store.update_topics().unwrap();
        add_chat(&store, "one", "One", 1.0);
        sql(
            &store,
            "PRAGMA foreign_keys = OFF;
             CREATE TABLE telegram_dm_topic_mode (chat_id TEXT PRIMARY KEY, user_id TEXT NOT NULL,
                 enabled INTEGER NOT NULL DEFAULT 1, activated_at REAL NOT NULL, updated_at REAL NOT NULL,
                 has_topics_enabled INTEGER, allows_users_to_create_topics INTEGER, capability_checked_at REAL,
                 intro_message_id TEXT, pinned_message_id TEXT);
             CREATE TABLE telegram_dm_topic_bindings (chat_id TEXT NOT NULL, thread_id TEXT NOT NULL,
                 user_id TEXT NOT NULL, session_key TEXT NOT NULL, session_id TEXT NOT NULL REFERENCES sessions(id),
                 managed_mode TEXT NOT NULL DEFAULT 'auto', linked_at REAL NOT NULL, updated_at REAL NOT NULL,
                 PRIMARY KEY (chat_id, thread_id));
             CREATE UNIQUE INDEX idx_telegram_dm_topic_bindings_session ON telegram_dm_topic_bindings(session_id);
             INSERT INTO telegram_dm_topic_mode (chat_id, user_id, activated_at, updated_at) VALUES ('42', '9', 1, 1);
             INSERT INTO telegram_dm_topic_bindings VALUES
                 ('42', '7', '9', 'route', 'one', 'auto', 1, 1), ('42', '8', '9', 'route', 'gone', 'auto', 1, 1);",
        );
        assert!(store.reader().unwrap().has_old_topics().unwrap());
        assert!(!uses(&store, "default", "9"));
        store.update_topics().unwrap();
        assert!(!store.reader().unwrap().has_old_topics().unwrap());
        assert!(uses(&store, "default", "9"));
        assert_eq!(stored(&store, "7").as_deref(), Some("one"));
        assert_eq!(stored(&store, "8"), None);
        let conn = Connection::open(store.path()).unwrap();
        let objects: i64 = conn
            .query_row(
                "SELECT count(*) FROM sqlite_master WHERE name LIKE 'telegram_dm%_legacy'
                     OR name LIKE 'idx_telegram_dm_topic_bindings_%'",
                [],
                |row| row.get(0),
            )
            .unwrap();
        assert_eq!(objects, 2);
    }
}
