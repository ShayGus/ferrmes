//! The chats. Hermes calls them sessions.

pub(crate) mod agent;
pub(crate) mod api;
pub(crate) mod compression;
pub(crate) mod exclusive;
mod flags;
pub(crate) mod leases;
pub(crate) mod listing;
pub(crate) mod local;
pub(crate) mod older;
pub(crate) mod orphans;
mod permissions;
mod preview;
mod profile;
mod read;
pub(crate) mod removal;
mod restarts;
mod route_recovery;
pub(crate) mod routing;
pub(crate) mod titles;
pub(crate) mod topics;
pub(crate) mod turns;
pub(crate) mod webhooks;

use ferrmes_types::{Json, NewSession, Session, SessionId, SessionLineageKind, Timestamp};
use rusqlite::{Connection, Transaction, named_params};
use sha2::{Digest, Sha256};

use crate::{
    Store, StoreError,
    columns::Cells,
    hermes_format::{is_blank, json},
    schema::marks,
};

const CREATE: &str = include_str!("create.sql");
/// `state_meta` keeps the name of each deleted chat behind this text.
const RETIRED_PREFIX: &str = "gateway.retired_session.v1.";

/// The names that Hermes writes into the settings of a chat: the chat that it replaced, and the chat that gave it a
/// task.
const RESET_FROM: &str = "_reset_from";
const DELEGATE_FROM: &str = "_delegate_from";

impl Store {
    /// The owner identified by this database's place in the Hermes profile tree.
    #[must_use]
    pub fn store_owner(&self) -> Option<String> {
        profile::owner(self.path())
    }

    fn profile_for_new_chat(&self, requested: Option<&str>) -> Option<String> {
        requested
            .filter(|name| !is_blank(name))
            .map(str::to_owned)
            .or_else(|| self.store_owner())
    }

    /// Saves a chat. If the chat is there, the values that it has stay, and only the missing ones are filled.
    ///
    /// # Errors
    ///
    /// If the chat was deleted, or if the file does not work.
    pub fn create_session(&mut self, session: &NewSession) -> Result<(), StoreError> {
        let details = &session.details;
        let route = &details.route;
        let profile = self.profile_for_new_chat(details.profile_name.as_deref());
        let origin = json::object_if_any(&route.origin);
        let model_config = model_config_to_json(session);
        self.write(|tx| {
            let has_parent = check_not_retired(tx, &session.id)?;
            let prompt = details.system_prompt.as_deref();
            let prompt_hash = prompt.map(|text| save_prompt(tx, text)).transpose()?;
            tx.prepare_cached(CREATE)?.execute(named_params! {
                ":id": session.id.as_str(),
                ":source": session.source.as_str(),
                ":user_id": route.user_id,
                ":session_key": route.session_key,
                ":chat_id": route.chat_id,
                ":chat_type": route.chat_type,
                ":thread_id": route.thread_id,
                ":model": details.model,
                ":model_config": model_config.as_ref().map(Json::as_str),
                ":system_prompt_hash": prompt_hash,
                ":parent": session.parent.as_ref().map(|parent| parent.id.as_str()),
                ":cwd": details.cwd,
                ":profile_name": profile,
                ":transport_profile": route.transport_profile,
                ":git_repo_root": details.git_repo_root,
                ":origin_json": origin.as_ref().map(Json::as_str),
                ":display_name": route.display_name,
                ":started_at": Timestamp::now().as_secs_f64(),
            })?;
            if prompt_hash.is_some() {
                // The chat can have kept another prompt, and then nobody uses the new one.
                delete_unused_prompts(tx)?;
            }
            if session.parent.is_some() {
                inherit_parent(tx, &session.id, !has_parent)?;
            }
            compression::stamp_ancestors(tx, &session.id)?;
            Ok(())
        })
    }

    /// Reads a chat, or nothing if there is none with this id.
    ///
    /// # Errors
    ///
    /// If the file does not work, or if it has a value that Hermes cannot read either: a text that is not UTF-8, or a
    /// whole number with more than 4300 digits in the settings, or an invalid session counter.
    pub fn session(&self, id: &SessionId) -> Result<Option<Session>, StoreError> {
        self.read(|conn| session(conn, id))
    }
}

/// See [`Store::session`].
pub(crate) fn session(conn: &Connection, id: &SessionId) -> Result<Option<Session>, StoreError> {
    conn.prepare_cached(
        // Hermes reads the tool names in the same step, so a damaged text of them stops the read too.
        "SELECT COALESCE(p.prompt, s.system_prompt) AS system_prompt,
             COALESCE(t.prompt, s.tool_names) AS tool_names, s.* FROM sessions s
         LEFT JOIN system_prompts p ON p.hash = s.system_prompt_hash
         LEFT JOIN system_prompts t ON t.hash = s.tool_names WHERE s.id = ?",
    )?
    .query([id.as_str()])?
    .next()?
    .map(|row| read::session(id, row))
    .transpose()
}

/// A deleted chat does not come back. A chat that is there counts, also if an older one with its id was deleted.
fn check_not_retired(tx: &Transaction<'_>, id: &SessionId) -> Result<bool, StoreError> {
    if let Some(row) = tx
        .prepare_cached("SELECT parent_session_id FROM sessions WHERE id = ?")?
        .query([id.as_str()])?
        .next()?
    {
        Cells::validate_text(row)?;
        return Ok(row.get::<_, Option<String>>(0)?.is_some());
    }
    if tx
        .prepare_cached("SELECT 1 FROM state_meta WHERE key = ?")?
        .exists([format!("{RETIRED_PREFIX}{id}")])?
    {
        return Err(StoreError::Retired(id.clone()));
    }
    Ok(false)
}

fn inherit_parent(tx: &Transaction<'_>, id: &SessionId, adds_edge: bool) -> rusqlite::Result<()> {
    tx.prepare_cached(
        "UPDATE sessions SET cwd = COALESCE(sessions.cwd, p.cwd),
            git_repo_root = COALESCE(sessions.git_repo_root, p.git_repo_root),
            git_branch = COALESCE(sessions.git_branch, p.git_branch),
            profile_name = COALESCE(sessions.profile_name,
                CASE WHEN p.session_key IS NULL OR sessions.session_key IS NULL
                    OR substr(p.session_key, 1, instr(substr(p.session_key, 7), ':') + 6)
                        = substr(sessions.session_key, 1, instr(substr(sessions.session_key, 7), ':') + 6)
                THEN p.profile_name END)
         FROM sessions AS p WHERE sessions.id = ? AND p.id = sessions.parent_session_id",
    )?.execute([id.as_str()])?;
    let not_marked = |markers: &[&str]| {
        let mut predicate = String::new();
        for name in markers {
            predicate.push_str(" AND COALESCE(");
            predicate.push_str(&marks::mark("sessions", name));
            predicate.push_str(", '') != p.id");
        }
        predicate
    };
    if adds_edge {
        // Once the edge exists, NULL membership is the user's choice, not a missing value.
        tx.prepare_cached(&format!(
            "UPDATE sessions SET project_id = COALESCE(sessions.project_id, p.project_id)
             FROM sessions AS p WHERE sessions.id = ? AND p.id = sessions.parent_session_id{}",
            not_marked(&[DELEGATE_FROM, RESET_FROM]),
        ))?
        .execute([id.as_str()])?;
    }
    tx.prepare_cached(&format!(
        "UPDATE sessions SET user_id = COALESCE(sessions.user_id, p.user_id),
            session_key = COALESCE(sessions.session_key, p.session_key),
            chat_id = COALESCE(sessions.chat_id, p.chat_id),
            chat_type = COALESCE(sessions.chat_type, p.chat_type),
            thread_id = COALESCE(sessions.thread_id, p.thread_id),
            display_name = COALESCE(sessions.display_name, p.display_name),
            origin_json = COALESCE(sessions.origin_json, p.origin_json),
            transport_profile = COALESCE(sessions.transport_profile, p.transport_profile)
         FROM sessions AS p WHERE sessions.id = ? AND p.id = sessions.parent_session_id
           AND p.end_reason = 'compression'{}",
        not_marked(&[DELEGATE_FROM, "_branched_from"]),
    ))?
    .execute([id.as_str()])?;
    Ok(())
}

/// Many chats have the same system prompt, so the file keeps each text one time. Returns the name of the text.
pub(crate) fn save_prompt(conn: &Connection, prompt: &str) -> rusqlite::Result<String> {
    let hash = base16ct::lower::encode_string(&Sha256::digest(prompt));
    conn.prepare_cached("INSERT OR IGNORE INTO system_prompts (hash, prompt) VALUES (?, ?)")?
        .execute((&hash, prompt))?;
    Ok(hash)
}

pub(crate) fn delete_unused_prompts(tx: &Transaction<'_>) -> rusqlite::Result<()> {
    tx.prepare_cached(
        "DELETE FROM system_prompts
         WHERE NOT EXISTS (SELECT 1 FROM sessions WHERE sessions.system_prompt_hash = system_prompts.hash)
             AND NOT EXISTS (SELECT 1 FROM sessions WHERE sessions.tool_names = system_prompts.hash)",
    )?
    .execute([])?;
    Ok(())
}

/// The settings for their cell. A chat that replaced another one is the chat itself, also if its settings say that another
/// chat gave it a task: Hermes hides a chat with such a mark from the lists.
fn model_config_to_json(session: &NewSession) -> Option<Json> {
    let mut config = std::borrow::Cow::Borrowed(&session.model_config);
    if let Some(parent) = &session.parent {
        let marker = match parent.kind {
            SessionLineageKind::None => None,
            SessionLineageKind::Delegate => Some(DELEGATE_FROM),
            SessionLineageKind::Branch => Some("_branched_from"),
            SessionLineageKind::Reset => Some(RESET_FROM),
        };
        if let Some(marker) = marker {
            config
                .to_mut()
                .insert(marker, Json::from(parent.id.as_str()));
        }
    }
    let has = |name| config.get(name).is_some_and(|value| !value.is_null());
    let session_key = session.details.route.session_key.as_deref();
    let has_route = session_key.is_some_and(|key| !key.is_empty());
    if has_route && has(RESET_FROM) && has(DELEGATE_FROM) {
        config.to_mut().remove(DELEGATE_FROM);
    }
    json::object_if_any(&config)
}
