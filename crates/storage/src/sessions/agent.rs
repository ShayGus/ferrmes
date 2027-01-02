//! What the agent of a chat keeps in the row of the chat: its system text, its tools and its settings, and how the chat
//! ended.

use std::time::Duration;

use ferrmes_types::{Json, JsonObject, SessionId, Timestamp};
use rusqlite::{OptionalExtension, Transaction};

use super::{delete_unused_prompts, local::WAIT, save_prompt};
use crate::{Reader, Store, StoreError, schema::meta};

/// The ends after which the next chat of the same place is a new one. Hermes counts them for each place.
const NEW_STARTS: [&str; 6] = [
    "session_reset",
    "session_switch",
    "idle",
    "daily",
    "suspended",
    "resume_pending_expired",
];

/// In `state_meta`, before the name of a chat: its last client closed it, and the chat did not end yet.
pub(super) const CLOSE_PREFIX: &str = "gateway.viewer_close.v1:";
/// The model that a program chose for a chat, in its settings.
const MODEL_LOCK: &str = "browser_model_lock";
/// How long the stamp of an activity waits for another program. Nobody misses one.
const WAIT_FOR_A_STAMP: Duration = Duration::from_millis(500);

/// The model server of a chosen model.
#[derive(Clone, Copy, Debug)]
pub struct ChosenServer<'s> {
    pub provider: &'s str,
    pub base_url: Option<&'s str>,
    pub api_mode: Option<&'s str>,
}

impl Store {
    /// Saves the system text of the newest `part` of a chat, in place of the one before.
    ///
    /// # Errors
    ///
    /// If the chat is missing, or if the file does not work.
    pub fn set_system_prompt(&mut self, part: &SessionId, prompt: &str) -> Result<(), StoreError> {
        self.write_for(WAIT, |tx| {
            let hash = save_prompt(tx, prompt)?;
            let changed = tx
                .prepare_cached(
                    "UPDATE sessions SET system_prompt_hash = ?, system_prompt = NULL WHERE id = ?",
                )?
                .execute((hash, part.as_str()))?;
            if changed == 0 {
                return Err(StoreError::NoSession(part.clone()));
            }
            Ok(delete_unused_prompts(tx)?)
        })
    }

    /// Saves the tools that the model gets in this `part` of a chat. Hermes keeps the text beside the system texts.
    ///
    /// # Errors
    ///
    /// If the chat is missing, or if the file does not work.
    pub fn set_tool_pin(&mut self, part: &SessionId, pin: &str) -> Result<(), StoreError> {
        self.write_for(WAIT, |tx| {
            let hash = save_prompt(tx, pin)?;
            let changed = tx
                .prepare_cached("UPDATE sessions SET tool_names = ? WHERE id = ?")?
                .execute((hash, part.as_str()))?;
            if changed == 0 {
                return Err(StoreError::NoSession(part.clone()));
            }
            Ok(delete_unused_prompts(tx)?)
        })
    }

    /// Changes some settings of this `part` of a chat. `null` removes a setting. The other settings stay.
    ///
    /// # Errors
    ///
    /// If the chat is missing, or if the file does not work.
    pub fn change_model_config(
        &mut self,
        part: &SessionId,
        changes: &JsonObject,
    ) -> Result<(), StoreError> {
        self.write_for(WAIT, |tx| {
            let config = changed_config(tx, part, changes)?;
            tx.prepare_cached("UPDATE sessions SET model_config = ? WHERE id = ?")?
                .execute((config.as_ref().map(Json::as_str), part.as_str()))?;
            Ok(())
        })
    }

    /// Notes the model that a program chose for a chat. Without a `model`, the one of the chat stays.
    ///
    /// Hermes: `update_session_runtime_lock` in `persistence/sqlite/conversation/_store/sessions.py`.
    ///
    /// # Errors
    ///
    /// If the chat is missing, or if the file does not work.
    pub fn lock_model(
        &mut self,
        session: &SessionId,
        lock: Json,
        model: Option<&str>,
    ) -> Result<(), StoreError> {
        let mut change = JsonObject::default();
        change.insert(MODEL_LOCK, lock);
        self.write(|tx| {
            let config = changed_config(tx, session, &change)?;
            tx.prepare_cached(
                "UPDATE sessions SET model_config = ?, model = COALESCE(?, model) WHERE id = ?",
            )?
            .execute((config.as_ref().map(Json::as_str), model, session.as_str()))?;
            Ok(())
        })
    }

    /// Notes the model server that the last turn of this `part` of a chat used. The same one again changes nothing.
    ///
    /// # Errors
    ///
    /// If the file does not work.
    pub fn set_runtime(
        &mut self,
        part: &SessionId,
        runtime: &JsonObject,
        model: &str,
    ) -> Result<(), StoreError> {
        const NAME: &str = "gateway_runtime";
        self.write_for(WAIT, |tx| {
            let row = tx
                .prepare_cached("SELECT model_config, model FROM sessions WHERE id = ?")?
                .query_row([part.as_str()], |row| {
                    Ok((
                        row.get::<_, Option<String>>(0)?,
                        row.get::<_, Option<String>>(1)?,
                    ))
                })
                .optional()?;
            let Some((config, old_model)) = row else {
                return Ok(());
            };
            let mut config = config
                .and_then(|text| Json::parse(&text).ok()?.to_object())
                .unwrap_or_default();
            let old = config.get(NAME).and_then(Json::to_object);
            let is_known = old.is_some_and(|old| {
                let mut parts = runtime.iter();
                parts.all(|(name, value)| old.get(&name.to_string_lossy()) == Some(value))
            });
            if is_known && old_model.as_deref() == Some(model) {
                return Ok(());
            }
            config.insert(NAME, Json::from(runtime));
            tx.prepare_cached("UPDATE sessions SET model_config = ?, model = ? WHERE id = ?")?
                .execute((Json::from(&config).as_str(), model, part.as_str()))?;
            Ok(())
        })
    }

    /// Notes the model that a person chose for this `part` of a chat. With a `server`, its name and address go beside the
    /// model; without one, the noted server stays. It reads and writes nothing for a chat that is not there.
    ///
    /// Hermes: `update_session_model` in `persistence/sqlite/conversation/_store/sessions.py`.
    ///
    /// # Errors
    ///
    /// If the file does not work.
    pub fn choose_model(
        &mut self,
        part: &SessionId,
        model: &str,
        server: Option<ChosenServer<'_>>,
    ) -> Result<(), StoreError> {
        self.write_for(WAIT, |tx| {
            let row = tx
                .prepare_cached("SELECT model_config FROM sessions WHERE id = ?")?
                .query_row([part.as_str()], |row| row.get::<_, Option<String>>(0))
                .optional()?;
            let Some(config) = row else {
                return Ok(());
            };
            let mut config = config
                .and_then(|text| Json::parse(&text).ok()?.to_object())
                .unwrap_or_default();
            config.remove(MODEL_LOCK);
            if !model.is_empty() {
                config.insert("model", Json::from(model));
            }
            if let Some(server) = server {
                let model = (!model.is_empty()).then_some(model);
                let runtime = serde_json::json!({
                    "provider": server.provider,
                    "base_url": server.base_url,
                    "api_mode": server.api_mode,
                    "model": model,
                });
                config.insert("provider", Json::from(server.provider));
                for (name, value) in [("base_url", server.base_url), ("api_mode", server.api_mode)]
                {
                    match value {
                        Some(value) => config.insert(name, Json::from(value)),
                        None => drop(config.remove(name)),
                    }
                }
                config.insert("gateway_runtime", Json::from(runtime));
            }
            let config = (!config.is_empty()).then(|| Json::from(&config));
            tx.prepare_cached("UPDATE sessions SET model = ?, model_config = ? WHERE id = ?")?
                .execute((model, config.as_ref().map(Json::as_str), part.as_str()))?;
            Ok(())
        })
    }

    /// Opens this `part` of a chat again after its end.
    ///
    /// # Errors
    ///
    /// If the file does not work.
    pub fn open_session_again(&mut self, part: &SessionId) -> Result<(), StoreError> {
        self.write_for(WAIT, |tx| Ok(super::local::open_again(tx, part.as_str())?))
    }

    /// Ends this `part` of a chat. The first end counts, so this changes nothing if it already ended.
    ///
    /// # Errors
    ///
    /// If the file does not work.
    pub fn end_session(&mut self, part: &SessionId, reason: &str) -> Result<(), StoreError> {
        self.write_for(WAIT, |tx| {
            let changed = tx
                .prepare_cached(
                    "UPDATE sessions SET ended_at = ?, end_reason = ? WHERE id = ? AND ended_at IS NULL",
                )?
                .execute((Timestamp::now().as_secs_f64(), reason, part.as_str()))?;
            if changed > 0 && NEW_STARTS.contains(&reason) {
                tx.prepare_cached(super::local::COUNT_RESET)?
                    .execute([part.as_str()])?;
            }
            Ok(())
        })
    }

    /// Notes that the last client closed the `chat`, before the chat ends. The next start of the gateway ends a chat that
    /// still has this note.
    ///
    /// # Errors
    ///
    /// If the file does not work.
    pub fn note_close(&mut self, chat: &SessionId, record: &str) -> Result<(), StoreError> {
        let key = format!("{CLOSE_PREFIX}{chat}");
        self.write_for(WAIT, |tx| Ok(meta::set(tx, &key, record)?))
    }

    /// Removes exactly this note of [`Store::note_close`]. A newer one stays.
    ///
    /// # Errors
    ///
    /// If the file does not work.
    pub fn forget_close(&mut self, chat: &SessionId, record: &str) -> Result<(), StoreError> {
        let key = format!("{CLOSE_PREFIX}{chat}");
        self.write_for(WAIT, |tx| {
            tx.prepare_cached("DELETE FROM state_meta WHERE key = ? AND value = ?")?
                .execute([&*key, record])?;
            Ok(())
        })
    }

    /// Says what the agent of this `part` of a chat does now. An older stamp than the one in the file changes nothing.
    ///
    /// # Errors
    ///
    /// If the file does not work.
    pub fn stamp_activity(
        &mut self,
        part: &SessionId,
        at: Timestamp,
        what: &str,
    ) -> Result<(), StoreError> {
        let what = short_activity(what);
        self.write_for(WAIT_FOR_A_STAMP, |tx| {
            tx.prepare_cached(
                "UPDATE sessions SET last_activity_at = ?1, last_activity_description = ?2,
                     last_activity_provenance = 'unknown'
                 WHERE id = ?3 AND (last_activity_at IS NULL OR last_activity_at < ?1)",
            )?
            .execute((at.as_secs_f64(), &what, part.as_str()))?;
            Ok(())
        })
    }

    /// Says that the agent does nothing now. The time of the last stamp stays.
    ///
    /// # Errors
    ///
    /// If the file does not work.
    pub fn clear_activity(&mut self, part: &SessionId) -> Result<(), StoreError> {
        self.write_for(WAIT_FOR_A_STAMP, |tx| {
            tx.prepare_cached(
                "UPDATE sessions SET last_activity_description = '', last_activity_provenance = 'unknown'
                 WHERE id = ?1 AND (COALESCE(last_activity_description, '') != ''
                     OR COALESCE(last_activity_provenance, '') NOT IN ('', 'unknown'))",
            )?
            .execute([part.as_str()])?;
            Ok(())
        })
    }
}

/// Hermes: `bound_activity_description` in `agent/session_activity.py`.
fn short_activity(what: &str) -> String {
    const LONGEST: usize = 120;
    let what = what.trim();
    if what.chars().count() <= LONGEST {
        return what.to_owned();
    }
    what.chars().take(LONGEST - 1).chain(['…']).collect()
}

impl Reader {
    /// The chats that [`Store::note_close`] left open, with their notes.
    ///
    /// # Errors
    ///
    /// If the file does not work.
    pub fn open_closes(&self) -> Result<Vec<(SessionId, String)>, StoreError> {
        self.read(|conn| Ok(meta::of_chats(conn, CLOSE_PREFIX)?))
    }

    /// The model that answered last in a chat and its provider. Without an answer, the ones that the chat began with.
    ///
    /// Hermes: `get_recent_session_model_route` in `persistence/sqlite/conversation/_store/sessions.py`.
    ///
    /// # Errors
    ///
    /// If the file does not work.
    pub fn last_server(
        &self,
        part: &SessionId,
    ) -> Result<(Option<String>, Option<String>), StoreError> {
        self.read(|conn| {
            let found = conn
                .prepare_cached(
                    "SELECT * FROM (
                         SELECT model, billing_provider FROM session_model_usage
                         WHERE session_id = ?1 AND task = '' AND model <> 'unknown' AND billing_provider <> ''
                         ORDER BY last_seen DESC, rowid DESC LIMIT 1)
                     UNION ALL SELECT model, billing_provider FROM sessions WHERE id = ?1",
                )?
                .query_row([part.as_str()], |row| Ok((row.get(0)?, row.get(1)?)))
                .optional()?;
            let is_set = |text: &String| !text.trim().is_empty();
            let (model, provider): (Option<String>, Option<String>) = found.unwrap_or_default();
            Ok((model.filter(is_set), provider.filter(is_set)))
        })
    }

    /// The text of [`Store::set_tool_pin`].
    ///
    /// # Errors
    ///
    /// If the file does not work.
    pub fn tool_pin(&self, part: &SessionId) -> Result<Option<String>, StoreError> {
        self.read(|conn| {
            let pin = conn
                .prepare_cached(
                    "SELECT COALESCE(p.prompt, s.tool_names) FROM sessions s
                     LEFT JOIN system_prompts p ON p.hash = s.tool_names WHERE s.id = ?",
                )?
                .query_row([part.as_str()], |row| row.get(0))
                .optional()?;
            Ok(pin.flatten())
        })
    }
}

/// The settings of a chat with the changes in them. Damaged settings count as none, as in Hermes.
fn changed_config(
    tx: &Transaction<'_>,
    part: &SessionId,
    changes: &JsonObject,
) -> Result<Option<Json>, StoreError> {
    let text = tx
        .prepare_cached("SELECT model_config FROM sessions WHERE id = ?")?
        .query_row([part.as_str()], |row| row.get::<_, Option<String>>(0))
        .optional()?
        .ok_or_else(|| StoreError::NoSession(part.clone()))?;
    let mut config = text
        .and_then(|text| Json::parse(&text).ok()?.to_object())
        .unwrap_or_default();
    for (name, value) in changes.iter() {
        let name = name.to_string_lossy();
        if value.is_null() {
            config.remove(&name);
        } else {
            config.insert(&name, value.clone());
        }
    }
    Ok((!config.is_empty()).then(|| Json::from(&config)))
}

#[cfg(test)]
mod tests {
    use ferrmes_types::{NewSession, Source};

    use super::*;
    use crate::StoreOptions;

    fn with_a_chat() -> (tempfile::TempDir, Store, SessionId) {
        let folder = tempfile::tempdir().unwrap();
        let mut store =
            Store::open(&folder.path().join("state.db"), StoreOptions::default()).unwrap();
        let id = SessionId::try_from("20260101_120000_abcdef".to_owned()).unwrap();
        let chat = NewSession::new(id.clone(), Source::try_from("cli".to_owned()).unwrap());
        store.create_session(&chat).unwrap();
        (folder, store, id)
    }

    fn texts(store: &Store) -> i64 {
        let conn = rusqlite::Connection::open(store.path()).unwrap();
        conn.query_row("SELECT count(*) FROM system_prompts", [], |row| row.get(0))
            .unwrap()
    }

    /// `update_system_prompt` and `update_session_tool_names` of Hermes keep one copy of each text, and drop a text that
    /// no chat uses.
    #[test]
    fn a_new_system_text_and_new_tools_replace_the_old_ones() {
        let (_folder, mut store, id) = with_a_chat();
        store.set_system_prompt(&id, "You are Hermes.").unwrap();
        store
            .set_tool_pin(&id, r#"{"version": "1.0.8", "tools": []}"#)
            .unwrap();
        store
            .set_system_prompt(&id, "You are Hermes. Be brief.")
            .unwrap();
        let chat = store.session(&id).unwrap().unwrap();
        assert_eq!(
            chat.details.system_prompt.as_deref(),
            Some("You are Hermes. Be brief.")
        );
        let pin = store.reader().unwrap().tool_pin(&id).unwrap();
        assert_eq!(pin.as_deref(), Some(r#"{"version": "1.0.8", "tools": []}"#));
        assert_eq!(texts(&store), 2);
    }

    /// `_merge_model_config_json` of Hermes: `None` removes a key, and the marks of other parts stay.
    #[test]
    fn a_change_of_the_settings_keeps_the_others() {
        let (_folder, mut store, id) = with_a_chat();
        let changes = |text: &str| Json::parse(text).unwrap().to_object().unwrap();
        store
            .change_model_config(
                &id,
                &changes(r#"{"_reset_from": "a", "_usage_anchor": {"n": 1}}"#),
            )
            .unwrap();
        store
            .change_model_config(
                &id,
                &changes(r#"{"_usage_anchor": null, "model": "small"}"#),
            )
            .unwrap();
        let conn = rusqlite::Connection::open(store.path()).unwrap();
        let text: String = conn
            .query_row("SELECT model_config FROM sessions", [], |row| row.get(0))
            .unwrap();
        assert_eq!(text, r#"{"_reset_from": "a", "model": "small"}"#);
    }

    /// `update_session_model` of Hermes: with a server it notes both, without one the noted server stays, and the lock of
    /// the browser goes.
    #[test]
    fn a_chosen_model_stands_beside_its_server() {
        let (_folder, mut store, id) = with_a_chat();
        let conn = rusqlite::Connection::open(store.path()).unwrap();
        let noted = || -> (String, serde_json::Value) {
            conn.query_row("SELECT model, model_config FROM sessions", [], |row| {
                let config: String = row.get(1)?;
                Ok((row.get(0)?, serde_json::from_str(&config).unwrap()))
            })
            .unwrap()
        };
        let before = r#"{"_reset_from": "a", "api_mode": "old", "browser_model_lock": true}"#;
        conn.execute("UPDATE sessions SET model_config = ?", [before])
            .unwrap();
        let address = "http://127.0.0.1:1/v1";
        let server = ChosenServer {
            provider: "custom",
            base_url: Some(address),
            api_mode: None,
        };
        store.choose_model(&id, "big", Some(server)).unwrap();
        let runtime = serde_json::json!({"provider": "custom", "base_url": address, "api_mode": null, "model": "big"});
        let mut expected = serde_json::json!({
            "_reset_from": "a", "model": "big", "provider": "custom", "base_url": address, "gateway_runtime": runtime,
        });
        assert_eq!(noted(), ("big".to_owned(), expected.clone()));
        store.choose_model(&id, "small", None).unwrap();
        expected["model"] = "small".into();
        assert_eq!(noted(), ("small".to_owned(), expected));
    }

    /// `end_session` of Hermes: "the first `end_reason` wins".
    #[test]
    fn the_first_end_of_a_chat_stays() {
        let (_folder, mut store, id) = with_a_chat();
        store.end_session(&id, "cli_close").unwrap();
        store.end_session(&id, "tui_close").unwrap();
        let chat = store.session(&id).unwrap().unwrap();
        assert_eq!(chat.end_reason.as_deref(), Some("cli_close"));
        assert!(chat.ended_at.is_some());
    }

    /// `_persist_close` and `forget_persisted_close` of Hermes: "never a newer close stored since".
    #[test]
    fn a_newer_close_of_a_chat_stays() {
        let (_folder, mut store, id) = with_a_chat();
        let older = r#"{"op": "0a", "reason": "cli_close"}"#;
        let newer = r#"{"op": "0b", "reason": "tui_close"}"#;
        store.note_close(&id, older).unwrap();
        store.note_close(&id, newer).unwrap();
        store.forget_close(&id, older).unwrap();
        let closes = store.reader().unwrap().open_closes().unwrap();
        assert_eq!(closes, [(id.clone(), newer.to_owned())]);
        store.forget_close(&id, newer).unwrap();
        assert_eq!(store.reader().unwrap().open_closes().unwrap(), []);
    }

    /// `touch_session_activity` and `clear_session_activity_labels` of Hermes: the time never goes back, and a chat that
    /// does nothing keeps it.
    #[test]
    fn the_stamp_of_an_activity_keeps_the_newest_time() {
        let (_folder, mut store, id) = with_a_chat();
        let at = Timestamp::from_secs_f64;
        let long = "x".repeat(121);
        store.stamp_activity(&id, at(20.0), &long).unwrap();
        store
            .stamp_activity(&id, at(10.0), "starting new turn")
            .unwrap();
        let stamp = |store: &Store| -> (f64, String, String) {
            let conn = rusqlite::Connection::open(store.path()).unwrap();
            conn.query_row(
                "SELECT last_activity_at, last_activity_description, last_activity_provenance FROM sessions",
                [],
                |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?)),
            )
            .unwrap()
        };
        let short = "x".repeat(119) + "…";
        assert_eq!(stamp(&store), (20.0, short, "unknown".to_owned()));
        store.clear_activity(&id).unwrap();
        assert_eq!(stamp(&store), (20.0, String::new(), "unknown".to_owned()));
    }
}
