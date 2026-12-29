//! What the agent of a chat keeps in the row of the chat: its system text, its tools and its settings, and how the chat
//! ended.

use ferrmes_types::{Json, JsonObject, SessionId, Timestamp};
use rusqlite::OptionalExtension;

use super::{delete_unused_prompts, local::WAIT, save_prompt};
use crate::{Reader, Store, StoreError};

/// The ends after which the next chat of the same place is a new one. Hermes counts them for each place.
const NEW_STARTS: [&str; 6] = [
    "session_reset",
    "session_switch",
    "idle",
    "daily",
    "suspended",
    "resume_pending_expired",
];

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
            let text = tx
                .prepare_cached("SELECT model_config FROM sessions WHERE id = ?")?
                .query_row([part.as_str()], |row| row.get::<_, Option<String>>(0))
                .optional()?
                .ok_or_else(|| StoreError::NoSession(part.clone()))?;
            // Damaged settings count as none, as in Hermes.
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
            let config = (!config.is_empty()).then(|| Json::from(&config));
            tx.prepare_cached("UPDATE sessions SET model_config = ? WHERE id = ?")?
                .execute((config.as_ref().map(Json::as_str), part.as_str()))?;
            Ok(())
        })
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
}

impl Reader {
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
}
