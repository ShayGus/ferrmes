//! The chats with a person at this computer, and their turns. Only the gateway makes them.

use std::{collections::BTreeMap, time::Duration};

use ferrmes_types::{
    BatchMessage, Json, JsonObject, NewSession, Route, Session, SessionId, Timestamp,
};
use rusqlite::{OptionalExtension, Transaction, named_params};

use super::{RESET_FROM, check_not_retired, leases::earlier_parts};
use crate::{
    Reader, Store, StoreError,
    messages::{check_open, turn::add_stop_note},
};

const CREATE: &str = include_str!("create_local.sql");
const ADD_USAGE: &str = include_str!("usage.sql");
const RESET: &str = include_str!("reset.sql");
/// Counts the new starts of a place, for example of the direct chat with a person.
const COUNT_RESET: &str = "INSERT INTO conversation_generations (source, session_key, generation)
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

impl Store {
    /// Saves a new chat of a client of the gateway. Returns `false` if the chat is there already, and then changes
    /// nothing.
    ///
    /// # Errors
    ///
    /// If the chat was deleted, or if the file does not work.
    pub fn create_local_session(
        &mut self,
        session: &NewSession,
        started_at: Timestamp,
    ) -> Result<bool, StoreError> {
        let details = &session.details;
        let route = &details.route;
        let profile = details
            .profile_name
            .clone()
            .or_else(|| self.options.profile.clone());
        self.write_for(WAIT, |tx| {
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

    /// Starts a turn, and returns its number. The newest `part` of the chat goes on if it ended.
    ///
    /// # Errors
    ///
    /// If the chat is missing, or if the file does not work.
    pub fn start_turn(&mut self, chat: &SessionId, part: &SessionId) -> Result<i64, StoreError> {
        self.write_for(WAIT, |tx| {
            let has_ended = tx
                .prepare_cached("SELECT end_reason IS NOT NULL FROM sessions WHERE id = ?")?
                .query_row([part.as_str()], |row| row.get(0))
                .optional()?;
            if has_ended.ok_or_else(|| StoreError::NoSession(part.clone()))? {
                open_again(tx, part.as_str())?;
            }
            count(tx, chat, "runtime_generation")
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
        let profile = self.options.profile.clone();
        self.write_for(WAIT, |tx| {
            tx.prepare_cached(SET_ROUTE)?.execute(named_params! {
                ":chat": chat.as_str(),
                ":part": part.as_str(),
                ":session_key": route.session_key,
                ":user_id": route.user_id,
                ":chat_id": route.chat_id,
                ":chat_type": route.chat_type,
                ":origin": Json::from(&route.origin).as_str(),
                ":profile": profile,
            })?;
            Ok(())
        })
    }

    /// Ends a turn, and returns the number of changes of the chat. If the gateway stopped the turn, the newest `part`
    /// of the chat gets a note about it, with the last row before the turn. The note takes the place of another one of
    /// the turn.
    ///
    /// # Errors
    ///
    /// If the chat is missing, or if the file does not work.
    pub fn end_turn(
        &mut self,
        chat: &SessionId,
        part: &SessionId,
        stop_note: Option<&(i64, BatchMessage)>,
    ) -> Result<i64, StoreError> {
        self.write_for(WAIT, |tx| {
            if let Some((last_row, note)) = stop_note {
                add_stop_note(tx, part, *last_row, note)?;
            }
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
        self.write_for(WAIT, |tx| {
            check_open(tx, part)?;
            let added = tx.prepare_cached(RESET)?.execute(named_params! {
                ":next": next.id.as_str(),
                ":part": part.as_str(),
                ":source": next.source,
                ":cwd": next.cwd,
                ":model": next.model,
                ":model_config": Json::from(&config).as_str(),
                ":started_at": next.started_at.as_secs_f64(),
            })?;
            if added == 0 {
                return Err(StoreError::NoSession(part.clone()));
            }
            tx.prepare_cached("UPDATE sessions SET ended_at = ?, end_reason = ? WHERE id = ?")?
                .execute((Timestamp::now().as_secs_f64(), RESET_END, part.as_str()))?;
            tx.prepare_cached(COUNT_RESET)?.execute([part.as_str()])?;
            let generation = count(tx, chat, "runtime_generation")?;
            Ok((generation, count(tx, chat, "runtime_revision")?))
        })
    }
}

impl Reader {
    /// The parts of a chat with a person at this computer, from the `first` one to the newest. The list is empty if the
    /// first part is missing. A row with the same route that does not come from a part of the chat is no part of it.
    ///
    /// Returns `None` if a part is missing, or if a part before the newest one did not end with a new start.
    ///
    /// # Errors
    ///
    /// If the file does not work.
    pub fn parts(&self, first: &SessionId) -> Result<Option<Vec<Session>>, StoreError> {
        self.read_once(|conn| {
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
        })
    }
}

/// Lets a chat go on that ended, and takes it out of the archive. A chat that a person put there stays there.
fn open_again(tx: &Transaction<'_>, part: &str) -> rusqlite::Result<()> {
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
fn count(tx: &Transaction<'_>, chat: &SessionId, counter: &str) -> Result<i64, StoreError> {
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
            let parts = reader.parts(&SessionId::new(first).unwrap()).unwrap();
            let parts = parts.as_ref().map(|parts| {
                let ids = parts.iter().map(|part| part.id.as_str());
                ids.collect::<Vec<_>>()
            });
            assert_eq!(parts, expected, "{first}");
        }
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
        assert_eq!(reader.parts(&chat).unwrap_err().to_string(), damaged);
        assert_eq!(log.lines(), [""; 0]);
        assert_eq!(reader.session(&chat).unwrap_err().to_string(), damaged);
        assert_eq!(log.lines().len(), 1, "{:?}", log.lines());
    }
}
