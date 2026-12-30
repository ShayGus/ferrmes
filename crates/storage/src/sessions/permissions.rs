//! What the file keeps about the permissions of a chat: which run of the gateway asked a question, the record of its
//! questions, and `/yolo`.

use ferrmes_types::{Json, SessionId, Timestamp};
use rusqlite::OptionalExtension;

use super::local::WAIT;
use crate::{Reader, Store, StoreError, schema::meta};

/// In `state_meta`, before the name of a chat: the questions that its turns asked a person.
const PROMPTS_PREFIX: &str = "gateway.prompts.v1.";

impl Store {
    /// Counts this start of a gateway and returns the new number. The caller must own the profile. A consent that a
    /// person gave to an earlier run never counts for this one.
    ///
    /// # Errors
    ///
    /// If the file does not work.
    pub fn begin_epoch(&mut self, instance_id: &str) -> Result<i64, StoreError> {
        self.write_for(WAIT, |tx| {
            let epoch = tx
                .prepare_cached(
                    "INSERT INTO runtime_epoch (singleton, epoch, instance_id) VALUES (1, 1, ?)
                     ON CONFLICT (singleton) DO UPDATE
                         SET epoch = runtime_epoch.epoch + 1, instance_id = excluded.instance_id
                     RETURNING epoch",
                )?
                .query_row([instance_id], |row| row.get(0))?;
            Ok(epoch)
        })
    }

    /// Saves the record of the questions of a `chat`, in place of the one before.
    ///
    /// # Errors
    ///
    /// If the file does not work.
    pub fn save_prompts(&mut self, chat: &SessionId, record: &str) -> Result<(), StoreError> {
        let key = format!("{PROMPTS_PREFIX}{chat}");
        self.write_for(WAIT, |tx| Ok(meta::set(tx, &key, record)?))
    }

    /// Saves the last `/yolo` of a chat in the entry of its `route`. `None` forgets it. Without an entry, there is
    /// nothing to save.
    ///
    /// # Errors
    ///
    /// If the entry is damaged, or if the file does not work.
    pub fn set_yolo(&mut self, route: &str, is_on: Option<bool>) -> Result<(), StoreError> {
        self.write_for(WAIT, |tx| {
            let Some(text) = entry_of(tx, route)? else {
                return Ok(());
            };
            let entry =
                Json::parse(&text).map_err(|error| StoreError::NotWritable(error.to_string()))?;
            let mut entry = entry
                .to_object()
                .ok_or_else(|| StoreError::NotWritable("the entry is no object".to_owned()))?;
            // An older Hermes knows only the first one, which does not tell "off" from "never changed".
            entry.insert("yolo", (is_on == Some(true)).into());
            entry.insert(
                "yolo_toggle",
                is_on.map_or(Json::from(serde_json::Value::Null), Json::from),
            );
            tx.prepare_cached(
                "UPDATE gateway_routing SET entry_json = ?1, updated_at = ?2
                 WHERE scope = '' AND session_key = ?3 AND entry_json IS NOT ?1",
            )?
            .execute((
                Json::from(&entry).as_str(),
                Timestamp::now().as_secs_f64(),
                route,
            ))?;
            Ok(())
        })
    }
}

impl Reader {
    /// The records of [`Store::save_prompts`] of all chats.
    ///
    /// # Errors
    ///
    /// If the file does not work.
    pub fn all_prompts(&self) -> Result<Vec<(SessionId, String)>, StoreError> {
        self.read(|conn| Ok(meta::of_chats(conn, PROMPTS_PREFIX)?))
    }

    /// The record of [`Store::save_prompts`].
    ///
    /// # Errors
    ///
    /// If the file does not work.
    pub fn prompts(&self, chat: &SessionId) -> Result<Option<String>, StoreError> {
        let key = format!("{PROMPTS_PREFIX}{chat}");
        self.read(|conn| Ok(meta::get(conn, &key)?))
    }

    /// The last `/yolo` in the entry of a `route`. `None` if nobody changed it.
    ///
    /// # Errors
    ///
    /// If the file does not work.
    pub fn yolo(&self, route: &str) -> Result<Option<bool>, StoreError> {
        let text = self.read(|conn| Ok(entry_of(conn, route)?))?;
        let entry: Option<serde_json::Value> =
            text.and_then(|text| serde_json::from_str(&text).ok());
        let Some(entry) = entry else {
            return Ok(None);
        };
        Ok(match entry.get("yolo_toggle") {
            Some(toggle) => toggle.as_bool(),
            None => entry
                .get("yolo")
                .and_then(serde_json::Value::as_bool)
                .filter(|is_on| *is_on),
        })
    }
}

fn entry_of(conn: &rusqlite::Connection, route: &str) -> rusqlite::Result<Option<String>> {
    conn.prepare_cached(
        "SELECT entry_json FROM gateway_routing WHERE scope = '' AND session_key = ?",
    )?
    .query_row([route], |row| row.get(0))
    .optional()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::StoreOptions;

    const ROUTE: &str = "agent:main:local:dm:20260101_120000_abcdef";

    fn store() -> (tempfile::TempDir, Store) {
        let folder = tempfile::tempdir().unwrap();
        let store = Store::open(&folder.path().join("state.db"), StoreOptions::default()).unwrap();
        (folder, store)
    }

    fn entry(store: &Store) -> String {
        let conn = rusqlite::Connection::open(store.path()).unwrap();
        conn.query_row("SELECT entry_json FROM gateway_routing", [], |row| {
            row.get(0)
        })
        .unwrap()
    }

    /// `begin_runtime_epoch` of Hermes: "1 on first acquisition", then one more for each owner.
    #[test]
    fn each_start_of_a_gateway_gets_the_next_number() {
        let (_folder, mut store) = store();
        assert_eq!(store.begin_epoch("first").unwrap(), 1);
        assert_eq!(store.begin_epoch("second").unwrap(), 2);
        let conn = rusqlite::Connection::open(store.path()).unwrap();
        let row: (i64, i64, String) = conn
            .query_row("SELECT * FROM runtime_epoch", [], |row| {
                Ok((row.get(0)?, row.get(1)?, row.get(2)?))
            })
            .unwrap();
        assert_eq!(row, (1, 2, "second".to_owned()));
    }

    /// `SessionEntry.from_dict` of Hermes: `yolo_toggle` decides, and in an older entry only `true` is a choice.
    #[test]
    fn yolo_that_nobody_changed_is_not_off() {
        let (_folder, mut store) = store();
        let conn = rusqlite::Connection::open(store.path()).unwrap();
        let save = |entry: &str| {
            conn.execute(
                "INSERT OR REPLACE INTO gateway_routing (scope, session_key, entry_json, updated_at)
                 VALUES ('', ?, ?, 1)",
                [ROUTE, entry],
            )
            .unwrap();
        };
        let reader = store.reader().unwrap();
        assert_eq!(reader.yolo(ROUTE).unwrap(), None);
        save(r#"{"yolo": false}"#);
        assert_eq!(reader.yolo(ROUTE).unwrap(), None);
        save(r#"{"yolo": true}"#);
        assert_eq!(reader.yolo(ROUTE).unwrap(), Some(true));
        save(r#"{"chat_type": "dm", "yolo": false, "yolo_toggle": null, "metadata": {}}"#);
        assert_eq!(reader.yolo(ROUTE).unwrap(), None);
        store.set_yolo(ROUTE, Some(true)).unwrap();
        assert_eq!(reader.yolo(ROUTE).unwrap(), Some(true));
        store.set_yolo(ROUTE, Some(false)).unwrap();
        assert_eq!(reader.yolo(ROUTE).unwrap(), Some(false));
        assert_eq!(
            entry(&store),
            r#"{"chat_type": "dm", "yolo": false, "yolo_toggle": false, "metadata": {}}"#
        );
    }

    #[test]
    fn a_chat_has_one_record_of_its_questions() {
        let (_folder, mut store) = store();
        let chat = SessionId::try_from("20260101_120000_abcdef".to_owned()).unwrap();
        store.save_prompts(&chat, "[]").unwrap();
        let newer = r#"[{"prompt_id":"approval_1","state":"open"}]"#;
        store.save_prompts(&chat, newer).unwrap();
        let reader = store.reader().unwrap();
        assert_eq!(reader.prompts(&chat).unwrap().as_deref(), Some(newer));
        assert_eq!(reader.all_prompts().unwrap(), [(chat, newer.to_owned())]);
    }
}
