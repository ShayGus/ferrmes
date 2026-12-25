//! The chats with a person at this computer, and their turns. Only the gateway makes them.

use std::{collections::BTreeMap, time::Duration};

use ferrmes_types::{Json, JsonObject, NewSession, Route, Session, SessionId, Timestamp};
use rusqlite::{OptionalExtension, Transaction, named_params};

use super::{RESET_FROM, check_not_retired};
use crate::{Reader, Store, StoreError};

const CREATE: &str = include_str!("create_local.sql");
const ADD_USAGE: &str = include_str!("usage.sql");
const RESET: &str = include_str!("reset.sql");
const SET_ROUTE: &str = include_str!("set_route.sql");
/// How long the gateway waits for another program, as in Hermes. A client waits for the answer.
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
            .or_else(|| self.profile.clone());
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

    /// Gives a chat of an older program the `route` of a chat of the gateway. A chat that has a route already stays as
    /// it is.
    ///
    /// # Errors
    ///
    /// If the file does not work.
    pub fn adopt_session(&mut self, chat: &SessionId, route: &Route) -> Result<(), StoreError> {
        self.write_for(WAIT, |tx| {
            tx.prepare_cached(
                "UPDATE sessions SET session_key = :session_key, user_id = :user_id, chat_id = :chat_id,
                     chat_type = :chat_type, origin_json = :origin
                 WHERE id = :id AND CONCAT(session_key, chat_id, origin_json) = ''",
            )?
            .execute(named_params! {
                ":id": chat.as_str(),
                ":session_key": route.session_key,
                ":user_id": route.user_id,
                ":chat_id": route.chat_id,
                ":chat_type": route.chat_type,
                ":origin": sorted_and_dense(&route.origin),
            })?;
            Ok(())
        })
    }

    /// Checks that the file can take a message for this chat now.
    ///
    /// # Errors
    ///
    /// If the chat is missing, or if the file does not work.
    pub fn check_session(&mut self, session: &SessionId) -> Result<(), StoreError> {
        self.write_for(WAIT, |tx| {
            // The subquery finds a file without its messages.
            let mut query = tx.prepare_cached(
                "SELECT EXISTS (SELECT 1 FROM messages WHERE session_id = sessions.id) FROM sessions WHERE id = ?",
            )?;
            if query.exists([session.as_str()])? {
                Ok(())
            } else {
                Err(StoreError::NoSession(session.clone()))
            }
        })
    }

    /// Starts a turn, and returns its number. The newest `part` of the chat goes on if it ended.
    ///
    /// # Errors
    ///
    /// If the chat is missing, or if the file does not work.
    pub fn start_turn(&mut self, chat: &SessionId, part: &SessionId) -> Result<u64, StoreError> {
        self.write_for(WAIT, |tx| {
            tx.prepare_cached(
                "UPDATE sessions SET ended_at = NULL, end_reason = NULL WHERE id = ?",
            )?
            .execute([part.as_str()])?;
            count(tx, chat, "runtime_generation")
        })
    }

    /// Ends a turn, and returns the number of changes of the chat. The newest `part` of the chat gets the `route` of a
    /// turn that really ran, and what the turn used.
    ///
    /// # Errors
    ///
    /// If the chat is missing, or if the file does not work.
    pub fn end_turn(
        &mut self,
        chat: &SessionId,
        part: &SessionId,
        route: Option<&Route>,
        usage: Option<&TurnUsage>,
    ) -> Result<u64, StoreError> {
        let profile = self.profile.clone();
        self.write_for(WAIT, |tx| {
            if let Some(usage) = usage {
                add_usage(tx, part, usage)?;
            }
            if let Some(route) = route {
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
            }
            count(tx, chat, "runtime_revision")
        })
    }

    /// Starts a chat new: the newest `part` ends and keeps its messages, and `next` is the newest part from now on.
    /// Returns the number of turns and the number of changes of the chat, which both count this.
    ///
    /// # Errors
    ///
    /// If the chat is missing, or if the file does not work.
    pub fn reset_local_session(
        &mut self,
        chat: &SessionId,
        part: &SessionId,
        next: &SessionId,
        started_at: Timestamp,
    ) -> Result<(u64, u64), StoreError> {
        let config = JsonObject::from_iter([(RESET_FROM.into(), Json::from(part.as_str()))]);
        self.write_for(WAIT, |tx| {
            let added = tx.prepare_cached(RESET)?.execute(named_params! {
                ":next": next.as_str(),
                ":part": part.as_str(),
                ":model_config": Json::from(&config).as_str(),
                ":started_at": started_at.as_secs_f64(),
            })?;
            if added == 0 {
                return Err(StoreError::NoSession(part.clone()));
            }
            tx.prepare_cached(
                "UPDATE sessions SET ended_at = ?, end_reason = 'session_reset' WHERE id = ?",
            )?
            .execute((Timestamp::now().as_secs_f64(), part.as_str()))?;
            let generation = count(tx, chat, "runtime_generation")?;
            Ok((generation, count(tx, chat, "runtime_revision")?))
        })
    }
}

impl Reader {
    /// The newest part of a chat with a person at this computer. All parts have the same route.
    ///
    /// # Errors
    ///
    /// If the file does not work.
    pub fn newest_part(&self, chat: &Session) -> Result<Session, StoreError> {
        let Some(key) = &chat.details.route.session_key else {
            return Ok(chat.clone());
        };
        self.read(|conn| {
            let id: Option<String> = conn
                .prepare_cached(
                    "SELECT id FROM sessions WHERE session_key = ? ORDER BY started_at DESC, rowid DESC LIMIT 1",
                )?
                .query_row([key], |row| row.get(0))
                .optional()?;
            let part = match id.and_then(|id| SessionId::new(id).ok()) {
                Some(id) => super::session(conn, &id)?,
                None => None,
            };
            Ok(part.unwrap_or_else(|| chat.clone()))
        })
    }
}

/// Adds one to a counter of the chat, and returns it. The first part has the counters for all parts.
fn count(tx: &Transaction<'_>, chat: &SessionId, counter: &str) -> Result<u64, StoreError> {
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
