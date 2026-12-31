//! The chat that a route goes on in after ferrmes stopped.
//!
//! The statements, the rules and the log lines are from Hermes Agent v1.0.8, copyright 2025 Nous Research, MIT
//! (`test-kit/HERMES-LICENSE`): `gateway/session.py`, `gateway/session_recovery.py`, `gateway/session_persistence.py`,
//! `persistence/sqlite/gateway/_routes.py` and `persistence/sqlite/conversation/_store/sessions.py`.

use std::{collections::HashSet, path::Path};

use ferrmes_types::{SessionId, str_repr};
use rusqlite::{Connection, OptionalExtension, Row, Transaction, named_params};
use serde_json::{Map, Value};
use tracing::{info, warn};

use super::{
    compression::tip,
    local::{COUNT_RESET, iso_local, open_again},
    routing::{
        ChannelOpen, DELEGATE_CHILD_SQL, OpenedChannel, RouteSource, claim, create_channel,
        opened_from_row, routes_of, routing_entry, session_id_of, upsert_route,
    },
};
use crate::{Store, StoreError};

/// How many helpers may stand between a helper and its chat. `_MAX_DELEGATE_PROVENANCE_HOPS` in Hermes.
const MOST_HELPERS: usize = 16;
/// Ends a chat on purpose. An end by accident, such as the end of the program, counts as open here: it would bring the
/// chat back.
const END_ON_PURPOSE: &str = "UPDATE sessions SET ended_at = ?, end_reason = ?
     WHERE id = ? AND (ended_at IS NULL OR end_reason IN
         ('agent_close', 'ws_orphan_reap', 'superseded_by_resume', 'startup_orphan_reap'))";
const HAS_MESSAGES: &str = "(COALESCE(s.message_count, 0) > 0
     OR EXISTS (SELECT 1 FROM messages WHERE messages.session_id = s.id LIMIT 1))";
/// The chat never ended, ended by accident, or went to another program that took it over.
const MAY_GO_ON: &str = "(s.ended_at IS NULL
     OR s.end_reason IN ('agent_close', 'ws_orphan_reap', 'superseded_by_resume', 'startup_orphan_reap')
     OR s.handoff_state = 'completed')";
/// The person left the conversation of `b` after the last activity of `s`.
const LEFT_LATER: &str = "b.ended_at IS NOT NULL
     AND b.end_reason IN
         ('session_reset', 'session_switch', 'idle', 'daily', 'suspended', 'resume_pending_expired')
     AND b.ended_at > COALESCE(s.last_activity_at, s.started_at)";

/// The fields of `SessionSource.to_dict` in Hermes, behind `platform`.
const SENDER: [&str; 7] = [
    "chat_id",
    "chat_name",
    "chat_type",
    "user_id",
    "user_name",
    "thread_id",
    "chat_topic",
];

/// A line for the log. It waits for the end of the write, which can start again.
enum Line {
    Info(String),
    Warning(String),
}

impl Line {
    fn log_all(lines: Vec<Self>) {
        for line in lines {
            match line {
                Self::Info(text) => info!(target: "gateway.session", "{text}"),
                Self::Warning(text) => warn!(target: "gateway.session", "{text}"),
            }
        }
    }
}

/// The columns of a chat that decide if a route may lead to it.
struct Chat {
    route: Option<String>,
    started_at: f64,
    ended_at: Option<f64>,
    end_reason: Option<String>,
    /// A helper of the agent works in it, and no conversation took it over.
    is_helper: bool,
    delegate_from: Option<String>,
}

/// A saved chat that a route can go on in.
struct Found {
    id: String,
    route: Option<String>,
    started_at: f64,
    last_activity_at: Option<f64>,
    has_messages: bool,
}

/// The id of a chat and the text of its route.
type Way = (String, Map<String, Value>);

/// What happens at the start with a route to a chat that ended.
enum Verdict {
    Keep,
    Replace(Map<String, Value>),
    Drop,
}

impl Store {
    /// Opens the chat of a route, or makes the chat and its route in one write.
    ///
    /// A route that is missing, or that leads to a chat that ended by accident, goes on in the last chat of the same
    /// conversation. A chat that the person left does not come back. A live chat keeps its platform, chat type, chat
    /// id, thread id, user id, route key and `/yolo`. A route that exists only in `sessions/sessions.json` is read from
    /// that file and is not written back there.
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
        let owner = self.store_owner();
        let profile = self.profile_for_new_chat(open.profile_name.as_deref());
        let (opened, lines) = self.write(|tx| {
            let mut lines = Vec::new();
            open_channel(
                tx,
                open,
                &home,
                owner.as_deref(),
                profile.as_deref(),
                &mut lines,
            )
            .map(|opened| (opened, lines))
        })?;
        Line::log_all(lines);
        Ok(opened)
    }

    /// Repairs the routes of one platform when the gateway starts. A route to a chat that ended by accident brings it
    /// back or leads to its last part, and a route to a chat that the person left goes away.
    ///
    /// `request` gives what a new message from the saved sender of a route would open.
    ///
    /// # Errors
    ///
    /// If the file does not work. Each route is then as before.
    pub fn restore_channel_routes(
        &mut self,
        scope: &str,
        platform: &str,
        now: f64,
        request: impl Fn(&str, &Map<String, Value>) -> Option<ChannelOpen>,
    ) -> Result<(), StoreError> {
        let home = self.home_dir();
        let owner = self.store_owner();
        let lines = self.write(|tx| {
            let mut lines = Vec::new();
            for (route, source) in routes_of(tx, scope, &home, now)? {
                let key = route.session_key.as_str();
                let Some(mut entry) = object(&route.entry_json) else {
                    continue;
                };
                if entry.get("platform").and_then(Value::as_str) != Some(platform) {
                    continue;
                }
                let healed = heal_origin(tx, key, platform, &mut entry)?;
                let open = entry
                    .get("origin")
                    .and_then(Value::as_object)
                    .and_then(|origin| request(key, origin));
                match verdict(tx, key, &entry, open.as_ref(), owner.as_deref(), &mut lines)? {
                    Verdict::Keep if healed => {
                        upsert_route(tx, key, scope, &text_of(entry), now)?;
                    }
                    Verdict::Keep => {}
                    Verdict::Replace(entry) => {
                        upsert_route(tx, key, scope, &text_of(entry), now)?;
                    }
                    // The older file is not written. A read of it leaves out a route to a chat that ended.
                    Verdict::Drop if source == RouteSource::Legacy => {}
                    Verdict::Drop => {
                        tx.prepare_cached(
                            "DELETE FROM gateway_routing WHERE scope = ? AND session_key = ?",
                        )?
                        .execute((scope, key))?;
                    }
                }
            }
            Ok(lines)
        })?;
        Line::log_all(lines);
        Ok(())
    }
}

/// Ends a chat on purpose, unless it ended on purpose before.
pub(super) fn end_on_purpose(
    tx: &Transaction<'_>,
    id: &str,
    reason: &str,
    now: f64,
) -> Result<(), StoreError> {
    let ended = tx
        .prepare_cached(END_ON_PURPOSE)?
        .execute((now, reason, id))?;
    if ended > 0 {
        tx.prepare_cached(COUNT_RESET)?.execute([id])?;
    }
    Ok(())
}

fn open_channel(
    tx: &Transaction<'_>,
    open: &ChannelOpen,
    home: &Path,
    owner: Option<&str>,
    profile: Option<&str>,
    lines: &mut Vec<Line>,
) -> Result<OpenedChannel, StoreError> {
    let stored = routing_entry(tx, &open.route_key, &open.scope, home, open.updated_at)?;
    let route = stored.and_then(|(route, source)| {
        let id = SessionId::new(session_id_of(&route.entry_json)?).ok()?;
        Some((id, object(&route.entry_json)?, route.entry_json, source))
    });
    let Some((id, mut entry, text, source)) = route else {
        return go_on_or_create(tx, open, owner, profile, lines);
    };
    let last = tip(tx, &id)?;
    let has_moved = last != id;
    let named = chat(tx, id.as_str())?;
    let is_over = named
        .as_ref()
        .is_none_or(|chat| chat.end_reason.is_some() || chat.is_helper);
    let is_suspended = entry.get("suspended") == Some(&Value::Bool(true));
    let taken_from = if is_over && !is_suspended {
        chat_before_helper(tx, &open.route_key, &id)?
    } else {
        None
    };
    if has_moved {
        lines.push(Line::Info(format!(
            "SessionStore healed compressed session mapping: {id} -> {last}"
        )));
    }
    // A suspension belongs to the part that the route named. After a move it counts from the next message.
    let is_suspended = is_suspended && !has_moved;
    let is_stale = if has_moved {
        chat(tx, last.as_str())?.is_some_and(|chat| chat.is_helper)
    } else {
        is_over
    };
    if !is_stale && !is_suspended {
        let lacks_origin = entry.get("origin").is_none_or(Value::is_null);
        if !has_moved && !lacks_origin && source == RouteSource::Database {
            return opened_from_row(tx, id.as_str(), &text, &open.scope, &open.route_key, false);
        }
        if lacks_origin
            && let Some(origin) = object(&open.entry_json).and_then(|mut new| new.remove("origin"))
        {
            entry.insert("origin".to_owned(), origin);
        }
        entry.insert("session_id".to_owned(), last.as_str().into());
        if has_moved {
            claim(tx, last.as_str(), open)?;
        }
        return lead_to(tx, open, last.as_str(), entry);
    }
    if let Some(chat) = taken_from {
        open_again(tx, &chat)?;
        claim(tx, &chat, open)?;
        lines.push(handed_back(&open.route_key, id.as_str(), &chat));
        give_back(&mut entry, &chat);
        return lead_to(tx, open, &chat, entry);
    }
    if is_stale {
        lines.push(Line::Warning(format!(
            "gateway.session: routing key {} -> {last} is ended in state.db but still live in sessions.json; dropping \
             stale entry and recovering/recreating the session (#54878)",
            str_repr(open.route_key.as_str()),
        )));
    }
    if is_suspended {
        return replace_suspended(tx, open, profile, &id, &entry);
    }
    go_on_or_create(tx, open, owner, profile, lines)
}

/// The new chat of a conversation that the person stopped. The old chat ends for good.
fn replace_suspended(
    tx: &Transaction<'_>,
    open: &ChannelOpen,
    profile: Option<&str>,
    old: &SessionId,
    entry: &Map<String, Value>,
) -> Result<OpenedChannel, StoreError> {
    end_on_purpose(tx, old.as_str(), "suspended", open.updated_at)?;
    let was_used = entry
        .get("last_prompt_tokens")
        .and_then(Value::as_f64)
        .is_some_and(|tokens| tokens > 0.0);
    let mut new = object(&open.entry_json).unwrap_or_default();
    new.insert("was_auto_reset".to_owned(), true.into());
    new.insert("auto_reset_reason".to_owned(), "suspended".into());
    new.insert("reset_had_activity".to_owned(), was_used.into());
    new.insert("prev_session_id".to_owned(), old.as_str().into());
    let open = ChannelOpen {
        entry_json: text_of(new),
        ..open.clone()
    };
    create_channel(tx, &open, profile, Some(old))
}

fn go_on_or_create(
    tx: &Transaction<'_>,
    open: &ChannelOpen,
    owner: Option<&str>,
    profile: Option<&str>,
    lines: &mut Vec<Line>,
) -> Result<OpenedChannel, StoreError> {
    match go_on(tx, open, owner, lines)? {
        Some((id, entry)) => lead_to(tx, open, &id, entry),
        None => create_channel(tx, open, profile, None),
    }
}

/// Brings the last chat of a conversation back. Returns its id and a new route text.
fn go_on(
    tx: &Transaction<'_>,
    open: &ChannelOpen,
    owner: Option<&str>,
    lines: &mut Vec<Line>,
) -> Result<Option<Way>, StoreError> {
    let Some(found) = last_chat(tx, open, owner)? else {
        return Ok(None);
    };
    if let Some(route) = found.route.as_deref().filter(|route| !route.is_empty())
        && route != open.route_key
        && profile_in(route).is_some_and(|profile| profile != owner.unwrap_or("custom"))
    {
        lines.push(Line::Warning(format!(
            "Gateway session DB recovery ignored {route} for {} because the row belongs to a different profile",
            open.route_key
        )));
        return Ok(None);
    }
    open_again(tx, &found.id)?;
    claim(tx, &found.id, open)?;
    let mut entry = object(&open.entry_json).unwrap_or_default();
    let active_at = found.last_activity_at.unwrap_or(found.started_at);
    entry.insert("session_id".to_owned(), found.id.as_str().into());
    entry.insert("created_at".to_owned(), iso_local(found.started_at).into());
    entry.insert("updated_at".to_owned(), iso_local(active_at).into());
    entry.insert("reset_had_activity".to_owned(), found.has_messages.into());
    Ok(Some((found.id, entry)))
}

/// `latest_session_for_peer` of Hermes: by the key of the route, then by the person and the place.
fn last_chat(
    conn: &Connection,
    open: &ChannelOpen,
    owner: Option<&str>,
) -> Result<Option<Found>, StoreError> {
    let found = |row: &Row<'_>| {
        Ok(Found {
            id: row.get(0)?,
            route: row.get(1)?,
            started_at: row.get(2)?,
            last_activity_at: row.get(3)?,
            has_messages: row.get(4)?,
        })
    };
    let head = format!(
        "SELECT s.id, s.session_key, s.started_at, s.last_activity_at, {HAS_MESSAGES} AS has_messages
         FROM sessions s WHERE s.source = :source AND NOT {DELEGATE_CHILD_SQL} AND {MAY_GO_ON}"
    );
    let by_key = format!(
        "{head} AND s.session_key = :route
           AND NOT EXISTS (SELECT 1 FROM sessions b
               WHERE b.session_key = s.session_key AND b.source = s.source AND {LEFT_LATER})
         ORDER BY has_messages DESC, COALESCE(s.last_activity_at, s.started_at) DESC LIMIT 1"
    );
    let source = open.platform.as_str();
    let row = conn
        .prepare_cached(&by_key)?
        .query_row(
            named_params! {":source": source, ":route": open.route_key},
            found,
        )
        .optional()?;
    if row.is_some() || open.chat_id.is_none() || open.chat_type.is_none() {
        return Ok(row);
    }
    // All bots have the same direct chat with a person, so another profile's chat can look the same.
    let by_place = format!(
        "{head} AND {HAS_MESSAGES}
           AND COALESCE(s.user_id, '') = COALESCE(:user, '') AND COALESCE(s.chat_id, '') = COALESCE(:chat, '')
           AND COALESCE(s.chat_type, '') = COALESCE(:chat_type, '')
           AND COALESCE(s.thread_id, '') = COALESCE(:thread, '')
           AND (:owner IS NULL OR COALESCE(s.profile_name, :owner) = :owner)
           AND NOT EXISTS (SELECT 1 FROM sessions b
               WHERE b.source = s.source AND COALESCE(b.user_id, '') = COALESCE(s.user_id, '')
                 AND COALESCE(b.chat_id, '') = COALESCE(s.chat_id, '')
                 AND COALESCE(b.chat_type, '') = COALESCE(s.chat_type, '')
                 AND COALESCE(b.thread_id, '') = COALESCE(s.thread_id, '')
                 AND (:owner IS NULL OR COALESCE(b.profile_name, :owner) = :owner) AND {LEFT_LATER})
         ORDER BY COALESCE(s.last_activity_at, s.started_at) DESC LIMIT 1"
    );
    let row = conn.prepare_cached(&by_place)?.query_row(
        named_params! {
            ":source": source,
            ":user": open.user_id,
            ":chat": open.chat_id,
            ":chat_type": open.chat_type,
            ":thread": open.thread_id,
            ":owner": owner,
        },
        found,
    );
    Ok(row.optional()?)
}

/// `_poisoned_route_owner` of Hermes: the chat whose route a helper took. `None` if the saved chats do not prove it.
fn chat_before_helper(
    conn: &Connection,
    route: &str,
    helper: &SessionId,
) -> Result<Option<String>, StoreError> {
    let Some(first) = chat(conn, helper.as_str())?.filter(|chat| chat.is_helper) else {
        return Ok(None);
    };
    let mut seen = HashSet::from([helper.as_str().to_owned()]);
    let (mut before, started_at) = (first.delegate_from, first.started_at);
    let (id, owner) = loop {
        let Some(parent) = before else {
            return Ok(None);
        };
        if seen.len() > MOST_HELPERS || !seen.insert(parent.clone()) {
            return Ok(None);
        }
        let Some(next) = chat(conn, &parent)? else {
            return Ok(None);
        };
        if !next.is_helper {
            break (parent, next);
        }
        before = next.delegate_from;
    };
    let was_left_before = owner.ended_at.is_some_and(|ended_at| {
        owner.end_reason.as_deref() != Some("session_switch") || ended_at < started_at
    });
    if owner.route.as_deref() != Some(route) || owner.started_at > started_at || was_left_before {
        return Ok(None);
    }
    let has_later = conn
        .prepare_cached(&format!(
            "SELECT 1 FROM sessions s
             WHERE s.session_key = :route AND s.id != :owner AND NOT {DELEGATE_CHILD_SQL}
               AND (s.ended_at IS NULL OR s.started_at > :started_at OR s.ended_at > :ended_at)"
        ))?
        .exists(named_params! {
            ":route": route,
            ":owner": id,
            ":started_at": owner.started_at,
            ":ended_at": owner.ended_at,
        })?;
    Ok((!has_later).then_some(id))
}

/// `_stale_entry_verdict` of Hermes. A chat without a row, or without a reason for its end, keeps its route.
fn verdict(
    tx: &Transaction<'_>,
    route: &str,
    entry: &Map<String, Value>,
    open: Option<&ChannelOpen>,
    owner: Option<&str>,
    lines: &mut Vec<Line>,
) -> Result<Verdict, StoreError> {
    let id = entry.get("session_id").and_then(Value::as_str);
    let Some(id) = id.and_then(|id| SessionId::new(id).ok()) else {
        return Ok(Verdict::Keep);
    };
    let Some(ended) = chat(tx, id.as_str())? else {
        return Ok(Verdict::Keep);
    };
    let Some(reason) = ended.end_reason.as_deref().map(str_repr) else {
        return Ok(Verdict::Keep);
    };
    let key = str_repr(route);
    if let Some(open) = open {
        let is_suspended = entry.get("suspended") == Some(&Value::Bool(true));
        if !is_suspended && let Some(chat) = chat_before_helper(tx, route, &id)? {
            open_again(tx, &chat)?;
            lines.push(handed_back(route, id.as_str(), &chat));
            let mut entry = entry.clone();
            give_back(&mut entry, &chat);
            return Ok(Verdict::Replace(entry));
        }
        // Read before the chat comes back, which can change the parts.
        let last = tip(tx, &id)?;
        if let Some((found, mut new)) = go_on(tx, open, owner, lines)? {
            if found == id.as_str() {
                lines.push(Line::Info(format!(
                    "gateway.session: reopened ended session {id} for sessions.json entry {key} \
                     (end_reason={reason}); keeping route"
                )));
                return Ok(Verdict::Keep);
            }
            lines.push(Line::Warning(format!(
                "gateway.session: repointing stale sessions.json entry {key} from ended {id} (end_reason={reason}) to \
                 recovered {found}"
            )));
            if last.as_str() == found
                && let Some(pin) = entry.get("prompt_pin").filter(|pin| !pin.is_null())
            {
                new.insert("prompt_pin".to_owned(), pin.clone());
            }
            return Ok(Verdict::Replace(new));
        }
    }
    lines.push(Line::Warning(format!(
        "gateway.session: pruning stale sessions.json entry {key} -> {id} (end_reason={reason}); left by a crashed \
         gateway"
    )));
    Ok(Verdict::Drop)
}

/// A route without a sender gets the one that its chat has. Returns `false` if nothing changed.
fn heal_origin(
    conn: &Connection,
    route: &str,
    platform: &str,
    entry: &mut Map<String, Value>,
) -> Result<bool, StoreError> {
    if entry.get("origin").is_some_and(|origin| !origin.is_null()) {
        return Ok(false);
    }
    let Some(id) = entry.get("session_id").and_then(Value::as_str) else {
        return Ok(false);
    };
    let saved = conn
        .prepare_cached(
            "SELECT origin_json, chat_id, display_name, chat_type, user_id, NULL, thread_id, NULL
             FROM sessions WHERE id = ? AND session_key = ? AND source = ?",
        )?
        .query_row((id, route, platform), |row| {
            let mut origin = Map::from_iter([("platform".to_owned(), platform.into())]);
            for (place, name) in SENDER.into_iter().enumerate() {
                let text: Option<String> = row.get(place + 1)?;
                origin.insert(name.to_owned(), text.into());
            }
            Ok((row.get::<_, Option<String>>(0)?, origin))
        })
        .optional()?;
    let Some((text, columns)) = saved else {
        return Ok(false);
    };
    let has_place =
        |origin: &Map<String, Value>| origin.get("chat_id").is_some_and(|id| !id.is_null());
    let own = text.as_deref().and_then(object).filter(&has_place);
    let Some(origin) = own.or_else(|| Some(columns).filter(has_place)) else {
        return Ok(false);
    };
    entry.insert("origin".to_owned(), Value::Object(origin));
    Ok(true)
}

/// The route keeps the choices of the person and loses the state of the helper's turn.
fn give_back(entry: &mut Map<String, Value>, chat: &str) {
    entry.insert("session_id".to_owned(), chat.into());
    for name in ["resume_pending", "suspended"] {
        entry.insert(name.to_owned(), false.into());
    }
    for name in [
        "active_turn_token",
        "active_turn_started_at",
        "resume_reason",
        "last_resume_marked_at",
    ] {
        entry.insert(name.to_owned(), Value::Null);
    }
}

fn handed_back(route: &str, helper: &str, chat: &str) -> Line {
    Line::Warning(format!(
        "gateway.session: route {} was taken over by delegate session {helper}; handed back to its chat session {chat}",
        str_repr(route)
    ))
}

fn lead_to(
    tx: &Transaction<'_>,
    open: &ChannelOpen,
    id: &str,
    entry: Map<String, Value>,
) -> Result<OpenedChannel, StoreError> {
    let text = text_of(entry);
    if !upsert_route(tx, &open.route_key, &open.scope, &text, open.updated_at)? {
        return Err(StoreError::NotWritable(
            "the route was not saved".to_owned(),
        ));
    }
    opened_from_row(tx, id, &text, &open.scope, &open.route_key, false)
}

fn chat(conn: &Connection, id: &str) -> Result<Option<Chat>, StoreError> {
    let sql = format!(
        "SELECT s.session_key, s.started_at, s.ended_at, s.end_reason, {DELEGATE_CHILD_SQL},
             CASE WHEN json_valid(s.model_config) AND json_type(s.model_config, '$._delegate_from') = 'text'
                  THEN json_extract(s.model_config, '$._delegate_from') END
         FROM sessions s WHERE s.id = ?"
    );
    let row = conn.prepare_cached(&sql)?.query_row([id], |row| {
        Ok(Chat {
            route: row.get(0)?,
            started_at: row.get(1)?,
            ended_at: row.get(2)?,
            end_reason: row.get(3)?,
            is_helper: row.get(4)?,
            delegate_from: row.get(5)?,
        })
    });
    Ok(row.optional()?)
}

/// `profile_from_session_key` of Hermes: the profile in a key `agent:<name>:...`.
fn profile_in(route: &str) -> Option<&str> {
    let mut parts = route.split(':');
    if parts.next() != Some("agent") {
        return None;
    }
    Some(match parts.next()? {
        "" | "main" => "default",
        "main~" => "main",
        name => name,
    })
}

fn object(text: &str) -> Option<Map<String, Value>> {
    match serde_json::from_str(text) {
        Ok(Value::Object(entry)) => Some(entry),
        _ => None,
    }
}

fn text_of(entry: Map<String, Value>) -> String {
    Value::Object(entry).to_string()
}

#[cfg(test)]
mod tests {
    use ferrmes_types::Source;

    use super::*;
    use crate::StoreOptions;

    /// All bots have the same direct chat with a person. The task asks for the conversation of Hermes, which never
    /// takes the chat of another profile. A chat without a profile belongs to this file.
    #[test]
    fn the_chat_of_another_profile_does_not_go_on() {
        let folder = tempfile::tempdir().unwrap();
        let path = folder.path().join("state.db");
        let options = StoreOptions {
            home: Some(folder.path().to_owned()),
            ..StoreOptions::default()
        };
        let store = Store::open(&path, options).unwrap();
        store.reader().unwrap();
        let conn = Connection::open(&path).unwrap();
        conn.execute_batch(
            "INSERT INTO sessions (id, source, user_id, chat_id, chat_type, started_at, message_count)
             VALUES ('chat', 'telegram', '42', '42', 'dm', 1700000000, 2)",
        )
        .unwrap();
        let open = ChannelOpen {
            id: SessionId::new("new").unwrap(),
            platform: Source::new("telegram").unwrap(),
            route_key: "agent:main:telegram:dm:42".to_owned(),
            scope: String::new(),
            chat_type: Some("dm".to_owned()),
            chat_id: Some("42".to_owned()),
            thread_id: None,
            user_id: Some("42".to_owned()),
            display_name: None,
            origin_json: None,
            profile_name: None,
            transport_profile: None,
            entry_json: "{}".to_owned(),
            updated_at: 1_700_000_100.0,
        };
        for (profile, is_found) in [(None, true), (Some("default"), true), (Some("work"), false)] {
            conn.execute("UPDATE sessions SET profile_name = ?", [profile])
                .unwrap();
            let found = last_chat(&conn, &open, Some("default")).unwrap();
            assert_eq!(found.is_some(), is_found, "{profile:?}");
        }
        // A file that belongs to no profile takes each of them.
        assert!(last_chat(&conn, &open, None).unwrap().is_some());
    }
}
