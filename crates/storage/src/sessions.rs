//! The chats. Hermes calls them sessions.

use rusqlite::{OptionalExtension, Row, Transaction, named_params, types::Value as Cell};
use serde_json::{Map, Value};
use sha2::{Digest, Sha256};
use tracing::warn;

use crate::{SessionId, Source, Store, StoreError, python, store::cell, time};

/// `state_meta` keeps the name of each deleted chat behind this text.
const RETIRED: &str = "gateway.retired_session.v1.";

/// Adds a chat. If the chat is there, the values that it has stay, and only the missing ones are filled.
///
/// Three rules are special. `unknown` is the source of a chat that Hermes made only to count tokens, so a real source
/// replaces it. A route writes `local` as the source, so `local` never replaces the place where a chat was made. And
/// a chat that knows only which chat it replaced takes the other settings from the new ones.
///
/// The text of the statement is from Hermes (MIT, see test-kit/HERMES-LICENSE).
const CREATE: &str = "
    INSERT INTO sessions (id, source, created_source, user_id, session_key, chat_id, chat_type, thread_id, model,
        model_config, system_prompt_hash, cwd, profile_name, transport_profile, git_repo_root, origin_json,
        display_name, started_at)
    VALUES (:id, :source, :source, :user_id, :session_key, :chat_id, :chat_type, :thread_id, :model,
        :model_config, :system_prompt_hash, :cwd, :profile_name, :transport_profile, :git_repo_root, :origin_json,
        :display_name, :started_at)
    ON CONFLICT (id) DO UPDATE SET
        source = CASE WHEN sessions.source = 'unknown' THEN excluded.source ELSE sessions.source END,
        created_source = CASE
            WHEN COALESCE(sessions.created_source, '') IN ('', 'unknown', 'local')
            THEN COALESCE(NULLIF(excluded.created_source, 'local'), sessions.created_source)
            ELSE sessions.created_source
        END,
        model = COALESCE(sessions.model, excluded.model),
        model_config = CASE
            WHEN excluded.model_config IS NOT NULL
                AND json_type(sessions.model_config, '$._reset_from') IS NOT NULL
                AND json_remove(sessions.model_config, '$._reset_from') = '{}'
            THEN json_set(json_remove(excluded.model_config, '$._delegate_from'),
                '$._reset_from', json_extract(sessions.model_config, '$._reset_from'))
            ELSE COALESCE(sessions.model_config, excluded.model_config)
        END,
        system_prompt_hash = COALESCE(sessions.system_prompt_hash, excluded.system_prompt_hash),
        system_prompt = CASE
            WHEN sessions.system_prompt_hash IS NULL AND excluded.system_prompt_hash IS NOT NULL THEN NULL
            ELSE sessions.system_prompt
        END,
        session_key = COALESCE(sessions.session_key, excluded.session_key),
        chat_id = COALESCE(sessions.chat_id, excluded.chat_id),
        chat_type = COALESCE(sessions.chat_type, excluded.chat_type),
        thread_id = COALESCE(sessions.thread_id, excluded.thread_id),
        cwd = COALESCE(sessions.cwd, excluded.cwd),
        profile_name = COALESCE(sessions.profile_name, excluded.profile_name),
        transport_profile = COALESCE(sessions.transport_profile, excluded.transport_profile),
        git_repo_root = COALESCE(sessions.git_repo_root, excluded.git_repo_root),
        origin_json = COALESCE(sessions.origin_json, excluded.origin_json),
        display_name = COALESCE(sessions.display_name, excluded.display_name)";

/// A chat to save.
#[derive(Clone, Debug)]
pub struct NewSession {
    pub id: SessionId,
    pub source: Source,
    pub user_id: Option<String>,
    /// The name of the route that brings messages to the chat.
    pub session_key: Option<String>,
    /// The chat, its kind and the thread in it, as the chat app names them.
    pub chat_id: Option<String>,
    pub chat_type: Option<String>,
    pub thread_id: Option<String>,
    pub display_name: Option<String>,
    /// Where the chat comes from, with all that the chat app says about it.
    pub origin: Map<String, Value>,
    pub model: Option<String>,
    pub model_config: Map<String, Value>,
    pub system_prompt: Option<String>,
    /// The folder that the chat works in, and the top folder of its Git repository.
    pub cwd: Option<String>,
    pub git_repo_root: Option<String>,
    /// The profile that the chat belongs to. Without a name it is the profile of the [`Store`].
    pub profile_name: Option<String>,
    /// The profile that the messages come in through.
    pub transport_profile: Option<String>,
}

impl NewSession {
    /// A chat with only a name and a source.
    #[must_use]
    pub fn new(id: SessionId, source: Source) -> Self {
        Self {
            id,
            source,
            user_id: None,
            session_key: None,
            chat_id: None,
            chat_type: None,
            thread_id: None,
            display_name: None,
            origin: Map::new(),
            model: None,
            model_config: Map::new(),
            system_prompt: None,
            cwd: None,
            git_repo_root: None,
            profile_name: None,
            transport_profile: None,
        }
    }
}

/// A chat as it is in the file.
///
/// The file has more about a chat, for example its title and its costs. Those values come here together with the parts
/// of the port that write them.
#[derive(Clone, Debug, PartialEq)]
pub struct Session {
    pub id: SessionId,
    pub source: Source,
    /// The source of the program that made the chat. A route can change [`source`](Self::source), but not this one.
    pub created_source: Option<String>,
    pub user_id: Option<String>,
    pub session_key: Option<String>,
    pub chat_id: Option<String>,
    pub chat_type: Option<String>,
    pub thread_id: Option<String>,
    pub display_name: Option<String>,
    /// Empty if the stored text is damaged.
    pub origin: Map<String, Value>,
    pub model: Option<String>,
    pub model_config: ModelConfig,
    pub system_prompt: Option<String>,
    pub cwd: Option<String>,
    pub git_repo_root: Option<String>,
    pub profile_name: Option<String>,
    pub transport_profile: Option<String>,
    /// Seconds since the start of 1970. It is 0 if the stored time makes no sense.
    pub started_at: f64,
    /// Nothing if the chat goes on, or if the stored time makes no sense.
    pub ended_at: Option<f64>,
    pub end_reason: Option<String>,
    pub message_count: i64,
    pub tool_call_count: i64,
}

/// The settings of the model for one chat.
#[derive(Clone, Debug, PartialEq)]
pub enum ModelConfig {
    /// The settings. A chat without any has an empty object.
    Known(Map<String, Value>),
    /// The stored text is not JSON. A writer must not replace it as if the chat had no settings.
    Damaged,
}

impl Store {
    /// Saves a chat. If the chat is there, the values that it has stay, and only the missing ones are filled.
    ///
    /// # Errors
    ///
    /// If the chat was deleted, or if the file does not work.
    pub fn create_session(&mut self, chat: &NewSession) -> Result<(), StoreError> {
        let profile = chat.profile_name.as_deref();
        let profile = profile
            .filter(|name| !python::strip(name).is_empty())
            .or(self.profile.as_deref())
            .map(str::to_owned);
        self.write(|change| {
            let is_new = !change
                .prepare_cached("SELECT 1 FROM sessions WHERE id = ?")?
                .exists([&chat.id])?;
            if is_new && is_retired(change, &chat.id)? {
                return Err(StoreError::Retired(chat.id.clone()));
            }
            let prompt = chat.system_prompt.as_deref();
            let prompt = prompt
                .map(|prompt| store_prompt(change, prompt))
                .transpose()?;
            change.prepare_cached(CREATE)?.execute(named_params! {
                ":id": chat.id,
                ":source": chat.source,
                ":user_id": chat.user_id,
                ":session_key": chat.session_key,
                ":chat_id": chat.chat_id,
                ":chat_type": chat.chat_type,
                ":thread_id": chat.thread_id,
                ":model": chat.model,
                ":model_config": model_config(chat)?,
                ":system_prompt_hash": prompt,
                ":cwd": chat.cwd,
                ":profile_name": profile,
                ":transport_profile": chat.transport_profile,
                ":git_repo_root": chat.git_repo_root,
                ":origin_json": stored_object(&chat.origin)?,
                ":display_name": chat.display_name,
                ":started_at": time::now(),
            })?;
            if prompt.is_some() {
                // The chat can have kept another text, and then nobody uses the new one.
                change
                    .prepare_cached(
                        "DELETE FROM system_prompts WHERE NOT EXISTS (SELECT 1 FROM sessions WHERE
                             sessions.system_prompt_hash = system_prompts.hash) AND NOT EXISTS (SELECT 1 FROM sessions
                             WHERE sessions.tool_names = system_prompts.hash)",
                    )?
                    .execute([])?;
            }
            Ok(())
        })
    }

    /// Reads a chat, or nothing if there is none with this name.
    ///
    /// # Errors
    ///
    /// If the file does not work.
    pub fn session(&self, id: &SessionId) -> Result<Option<Session>, StoreError> {
        let chat = self
            .base
            .prepare_cached(
                "SELECT s.*, COALESCE(p.prompt, s.system_prompt) AS prompt_text FROM sessions s
                 LEFT JOIN system_prompts p ON p.hash = s.system_prompt_hash WHERE s.id = ?",
            )?
            .query_row([id], read)
            .optional()?;
        Ok(chat)
    }
}

fn is_retired(change: &Transaction<'_>, id: &SessionId) -> rusqlite::Result<bool> {
    change
        .prepare_cached("SELECT 1 FROM state_meta WHERE key = ?")?
        .exists([format!("{RETIRED}{id}")])
}

/// Many chats have the same system prompt, so the file keeps each text one time. Returns the name of the text.
fn store_prompt(change: &Transaction<'_>, prompt: &str) -> rusqlite::Result<String> {
    let hash = base16ct::lower::encode_string(&Sha256::digest(prompt));
    change
        .prepare_cached("INSERT OR IGNORE INTO system_prompts (hash, prompt) VALUES (?, ?)")?
        .execute((&hash, prompt))?;
    Ok(hash)
}

/// The settings as text. A chat that replaced another one is the chat itself, also if its settings say that another
/// chat gave it a task: Hermes hides a chat with such a mark from the lists.
fn model_config(chat: &NewSession) -> serde_json::Result<Option<String>> {
    let has = |name| {
        chat.model_config
            .get(name)
            .is_some_and(|value| !value.is_null())
    };
    let has_route = chat.session_key.as_ref().is_some_and(|key| !key.is_empty());
    if has_route && has("_reset_from") && has("_delegate_from") {
        let mut config = chat.model_config.clone();
        config.shift_remove("_delegate_from");
        return stored_object(&config);
    }
    stored_object(&chat.model_config)
}

/// The JSON of an object. An empty one is not stored.
pub(crate) fn stored_object(object: &Map<String, Value>) -> serde_json::Result<Option<String>> {
    (!object.is_empty())
        .then(|| python::dumps(object))
        .transpose()
}

fn read(row: &Row<'_>) -> rusqlite::Result<Session> {
    let id: SessionId = row.get("id")?;
    let time = |name: &str| -> rusqlite::Result<Option<f64>> {
        let time = match row.get(name)? {
            Cell::Null => return Ok(None),
            Cell::Real(seconds) => time::trusted(seconds),
            _ => None,
        };
        if time.is_none() {
            warn!(chat = %id, name, "the stored time of a chat makes no sense, so it is not used");
        }
        Ok(time)
    };
    let origin: Option<String> = cell(row, "origin_json")?;
    Ok(Session {
        started_at: time("started_at")?.unwrap_or_default(),
        ended_at: time("ended_at")?,
        source: row.get("source")?,
        created_source: cell(row, "created_source")?,
        user_id: cell(row, "user_id")?,
        session_key: cell(row, "session_key")?,
        chat_id: cell(row, "chat_id")?,
        chat_type: cell(row, "chat_type")?,
        thread_id: cell(row, "thread_id")?,
        display_name: cell(row, "display_name")?,
        origin: origin.map_or_else(Map::new, |origin| shown_origin(&id, &origin)),
        model: cell(row, "model")?,
        model_config: known(cell(row, "model_config")?),
        system_prompt: cell(row, "prompt_text")?,
        cwd: cell(row, "cwd")?,
        git_repo_root: cell(row, "git_repo_root")?,
        profile_name: cell(row, "profile_name")?,
        transport_profile: cell(row, "transport_profile")?,
        end_reason: cell(row, "end_reason")?,
        message_count: cell(row, "message_count")?,
        tool_call_count: cell(row, "tool_call_count")?,
        id,
    })
}

/// The settings from their text. JSON that is no object counts as no settings, as in Hermes.
fn known(config: Option<String>) -> ModelConfig {
    let config = config.unwrap_or_default();
    if python::strip(&config).is_empty() {
        return ModelConfig::Known(Map::new());
    }
    match python::loads(&config) {
        Some(Value::Object(config)) => ModelConfig::Known(config),
        Some(_) => ModelConfig::Known(Map::new()),
        None => ModelConfig::Damaged,
    }
}

fn shown_origin(chat: &SessionId, origin: &str) -> Map<String, Value> {
    if let Some(Value::Object(origin)) = python::loads(origin) {
        return origin;
    }
    warn!(%chat, "the stored origin of a chat is damaged, so it is not used");
    Map::new()
}
