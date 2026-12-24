//! The chats. Hermes calls them sessions.

mod read;

use ferrmes_types::{NewSession, Session, SessionId, Timestamp};
use rusqlite::{OptionalExtension, Transaction, named_params};
use sha2::{Digest, Sha256};

use crate::{
    Store, StoreError,
    hermes_format::{is_blank, json},
};

const CREATE: &str = include_str!("create.sql");
/// `state_meta` keeps the name of each deleted chat behind this text.
const RETIRED_PREFIX: &str = "gateway.retired_session.v1.";

/// The names that Hermes writes into the settings of a chat: the chat that it replaced, and the chat that gave it a
/// task.
const RESET_FROM: &str = "_reset_from";
const DELEGATE_FROM: &str = "_delegate_from";

impl Store {
    /// Saves a chat. If the chat is there, the values that it has stay, and only the missing ones are filled.
    ///
    /// # Errors
    ///
    /// If the chat was deleted, or if the file does not work.
    pub fn create_session(&mut self, session: &NewSession) -> Result<(), StoreError> {
        let details = &session.details;
        let route = &details.route;
        let own_profile = self.profile.clone();
        let profile = details.profile_name.as_deref();
        let profile = profile
            .filter(|name| !is_blank(name))
            .or(own_profile.as_deref());
        let origin = json::to_string_if_any(&route.origin)?;
        let model_config = model_config_to_text(session)?;
        self.write(|tx| {
            check_not_retired(tx, &session.id)?;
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
                ":model_config": model_config,
                ":system_prompt_hash": prompt_hash,
                ":cwd": details.cwd,
                ":profile_name": profile,
                ":transport_profile": route.transport_profile,
                ":git_repo_root": details.git_repo_root,
                ":origin_json": origin,
                ":display_name": route.display_name,
                ":started_at": Timestamp::now().as_secs_f64(),
            })?;
            if prompt_hash.is_some() {
                // The chat can have kept another prompt, and then nobody uses the new one.
                delete_unused_prompts(tx)?;
            }
            Ok(())
        })
    }

    /// Reads a chat, or nothing if there is none with this id.
    ///
    /// # Errors
    ///
    /// If the file does not work.
    pub fn session(&self, id: &SessionId) -> Result<Option<Session>, StoreError> {
        let session = self
            .conn
            .prepare_cached(
                "SELECT s.*, COALESCE(p.prompt, s.system_prompt) AS prompt_text FROM sessions s
                 LEFT JOIN system_prompts p ON p.hash = s.system_prompt_hash WHERE s.id = ?",
            )?
            .query_row([id.as_str()], |row| read::session(id, row))
            .optional()?;
        Ok(session)
    }
}

/// A deleted chat does not come back. A chat that is there counts, also if an older one with its id was deleted.
fn check_not_retired(tx: &Transaction<'_>, id: &SessionId) -> Result<(), StoreError> {
    let is_retired = tx
        .prepare_cached(
            "SELECT 1 FROM state_meta WHERE key = ? AND NOT EXISTS (SELECT 1 FROM sessions WHERE id = ?)",
        )?
        .exists([&format!("{RETIRED_PREFIX}{id}"), id.as_str()])?;
    if is_retired {
        return Err(StoreError::Retired(id.clone()));
    }
    Ok(())
}

/// Many chats have the same system prompt, so the file keeps each text one time. Returns the name of the text.
fn save_prompt(tx: &Transaction<'_>, prompt: &str) -> rusqlite::Result<String> {
    let hash = base16ct::lower::encode_string(&Sha256::digest(prompt));
    tx.prepare_cached("INSERT OR IGNORE INTO system_prompts (hash, prompt) VALUES (?, ?)")?
        .execute((&hash, prompt))?;
    Ok(hash)
}

fn delete_unused_prompts(tx: &Transaction<'_>) -> rusqlite::Result<()> {
    tx.prepare_cached(
        "DELETE FROM system_prompts
         WHERE NOT EXISTS (SELECT 1 FROM sessions WHERE sessions.system_prompt_hash = system_prompts.hash)
             AND NOT EXISTS (SELECT 1 FROM sessions WHERE sessions.tool_names = system_prompts.hash)",
    )?
    .execute([])?;
    Ok(())
}

/// The settings as text. A chat that replaced another one is the chat itself, also if its settings say that another
/// chat gave it a task: Hermes hides a chat with such a mark from the lists.
fn model_config_to_text(session: &NewSession) -> serde_json::Result<Option<String>> {
    let config = &session.model_config;
    let has = |name| config.get(name).is_some_and(|value| !value.is_null());
    let session_key = session.details.route.session_key.as_deref();
    let has_route = session_key.is_some_and(|key| !key.is_empty());
    if has_route && has(RESET_FROM) && has(DELEGATE_FROM) {
        let mut config = config.clone();
        config.shift_remove(DELEGATE_FROM);
        return json::to_string_if_any(&config);
    }
    json::to_string_if_any(config)
}
