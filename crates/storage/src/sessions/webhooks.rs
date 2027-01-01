//! The saved messages of webhooks. Each delivery has a chat of its own, and that chat ends with its only answer.
//!
//! Ported from `persistence/sqlite/authority/_admission_owner.py`, `persistence/sqlite/authority/_runtime_ends.py` and
//! `persistence/sqlite/gateway/routing.py` of Hermes Agent v1.0.8 (MIT, see test-kit/HERMES-LICENSE).

use std::collections::HashSet;

use ferrmes_types::{Json, SessionId, Timestamp};

use super::{
    local::WAIT,
    turns::{AdmissionRow, AdmissionStatus, admission_row},
};
use crate::{Reader, Store, StoreError};

/// Why the chat of a webhook ends.
const COMPLETE: &str = "webhook_complete";

/// The chat that a message was sent to, as another app knows it.
#[derive(Clone, Copy, Debug)]
pub struct Origin<'a> {
    pub platform: &'a str,
    pub chat_id: &'a str,
    /// An empty text is a chat without threads.
    pub thread_id: &'a str,
}

impl Store {
    /// Ends the chat of a webhook whose `delivery` has its end. False: it ended before, it goes on, or another gateway
    /// has it now.
    ///
    /// # Errors
    ///
    /// If the file does not work.
    pub fn end_webhook_chat(
        &mut self,
        epoch: i64,
        delivery: &AdmissionRow,
    ) -> Result<bool, StoreError> {
        let Some(generation) = delivery
            .generation
            .filter(|_| delivery.status == AdmissionStatus::Terminal)
        else {
            return Ok(false);
        };
        let chat = &delivery.target_session_id;
        self.write_for(WAIT, |tx| {
            let changed = tx
                .prepare_cached(
                    "UPDATE sessions SET ended_at = ?, end_reason = ?
                     WHERE id = ? AND ended_at IS NULL AND runtime_generation = ?
                       AND EXISTS (SELECT 1 FROM runtime_epoch WHERE singleton = 1 AND epoch = ?)
                       AND EXISTS (SELECT 1 FROM session_admissions WHERE admission_id = ?
                         AND target_session_id = ? AND status = 'terminal' AND generation = ? AND owner_epoch = ?)
                       AND NOT EXISTS (SELECT 1 FROM session_admissions
                         WHERE target_session_id = ? AND status != 'terminal')",
                )?
                .execute((
                    Timestamp::now().as_secs_f64(),
                    COMPLETE,
                    chat,
                    generation,
                    epoch,
                    &delivery.admission_id,
                    chat,
                    generation,
                    delivery.owner_epoch,
                    chat,
                ))?;
            Ok(changed > 0)
        })
    }
}

impl Reader {
    /// The messages that came with this id from this sender, in any chat.
    ///
    /// # Errors
    ///
    /// If the file does not work.
    pub fn admissions_of_request(
        &self,
        principal_id: &str,
        request_id: &str,
    ) -> Result<Vec<AdmissionRow>, StoreError> {
        self.read(|conn| {
            conn.prepare_cached(
                "SELECT seq, admission_id, request_id, principal_id, target_session_id,
                        payload_json, intent, status, outcome, owner_epoch, generation, transcript_mark
                 FROM session_admissions
                 WHERE principal_id = ? AND request_id = ?
                 ORDER BY seq",
            )?
            .query_map([principal_id, request_id], |row| Ok(admission_row(row)))?
            .map(|row| row?)
            .collect()
        })
    }

    /// The saved deliveries of the chat of a webhook. Later messages of the gateway itself in that chat do not count.
    ///
    /// # Errors
    ///
    /// If the file does not work.
    pub fn webhook_deliveries(&self, chat_id: &str) -> Result<Vec<Json>, StoreError> {
        self.read(|conn| {
            conn.prepare_cached(
                "SELECT payload_json FROM session_admissions
                 WHERE json_extract(payload_json, '$.native_text_v1.source.chat_id') = ?
                   AND json_extract(payload_json, '$.native_text_v1.source.platform') = 'webhook'
                   AND json_extract(payload_json, '$.native_text_v1.automation') IS NULL",
            )?
            .query_map([chat_id], |row| row.get::<_, String>(0))?
            .map(|payload| Ok(Json::parse(&payload?)?))
            .collect()
        })
    }

    /// The deliveries that have their end, and whose chat is still open.
    ///
    /// # Errors
    ///
    /// If the file does not work.
    pub fn open_webhook_deliveries(&self) -> Result<Vec<AdmissionRow>, StoreError> {
        self.read(|conn| {
            conn.prepare_cached(
                "SELECT a.seq, a.admission_id, a.request_id, a.principal_id, a.target_session_id,
                        a.payload_json, a.intent, a.status, a.outcome, a.owner_epoch, a.generation, a.transcript_mark
                 FROM sessions AS s JOIN session_admissions AS a ON a.target_session_id = s.id
                 WHERE s.source = 'webhook' AND s.ended_at IS NULL
                   AND a.status = 'terminal' AND a.generation IS NOT NULL
                   AND json_extract(a.payload_json, '$.native_text_v1.source.platform') = 'webhook'
                   AND json_extract(a.payload_json, '$.native_text_v1.automation') IS NULL",
            )?
            .query_map([], |row| Ok(admission_row(row)))?
            .map(|row| row?)
            .collect()
        })
    }

    /// The newest open chat that an app has with this place. None if more than one person talks there, because nothing
    /// says which one is meant.
    ///
    /// # Errors
    ///
    /// If the file does not work.
    pub fn chat_of_origin(&self, origin: Origin<'_>) -> Result<Option<SessionId>, StoreError> {
        if origin.platform.is_empty() || origin.chat_id.is_empty() {
            return Ok(None);
        }
        let rows: Vec<(String, Option<String>)> = self.read(|conn| {
            conn.prepare_cached(
                "SELECT id, CAST(user_id AS TEXT) FROM sessions
                 WHERE LOWER(source) = LOWER(?) AND session_key IS NOT NULL AND chat_id = ? AND ended_at IS NULL
                   AND COALESCE(thread_id, '') = ?
                 ORDER BY started_at DESC",
            )?
            .query_map(
                [origin.platform, origin.chat_id, origin.thread_id],
                |row| Ok((row.get(0)?, row.get(1)?)),
            )?
            .map(|row| Ok(row?))
            .collect()
        })?;
        let users = rows
            .iter()
            .filter_map(|(_, user)| Some(user.as_ref()?.trim()));
        let users: HashSet<_> = users.filter(|user| !user.is_empty()).collect();
        let newest = rows.first().filter(|_| users.len() < 2);
        Ok(newest.and_then(|(id, _)| SessionId::new(id.as_str()).ok()))
    }
}

#[cfg(test)]
mod tests {
    use ferrmes_types::{NewSession, Source};
    use serde_json::json;
    use tempfile::TempDir;

    use super::*;
    use crate::{
        AdmissionIntent, ClaimOutcome, ExpectedHead, NewAdmission, SettleAdmission, StoreOptions,
        TurnOutcome,
    };

    fn store_with(chats: &[&str]) -> (TempDir, Store) {
        let home = tempfile::tempdir().unwrap();
        let mut store =
            Store::open(&home.path().join("state.db"), StoreOptions::default()).unwrap();
        for chat in chats {
            let session = NewSession::new(
                SessionId::new(*chat).unwrap(),
                Source::new("webhook").unwrap(),
            );
            store.create_session(&session).unwrap();
        }
        (home, store)
    }

    fn change(store: &mut Store, statement: &str) {
        store
            .write_for(WAIT, |tx| Ok(tx.execute(statement, [])?))
            .unwrap();
    }

    fn end_of(store: &Store, chat: &str) -> Option<String> {
        let reader = store.reader().unwrap();
        let end = reader.read(|conn| {
            Ok(conn.query_row(
                "SELECT end_reason FROM sessions WHERE id = ?",
                [chat],
                |row| row.get(0),
            )?)
        });
        end.unwrap()
    }

    /// A delivery in this chat whose turn has its end.
    fn settled(store: &mut Store, epoch: i64, chat: &SessionId, request: &str) -> AdmissionRow {
        let payload = Json::from(
            json!({"text": "One", "native_text_v1": {"source": {"platform": "webhook", "chat_id": "d1"}}}),
        );
        let (row, _) = store
            .admit_session_input(NewAdmission {
                epoch,
                principal_id: "messaging:hook",
                session_id: chat,
                request_id: request,
                payload: &payload,
                intent: AdmissionIntent::Queue,
                api: None,
            })
            .unwrap();
        let claimed = store
            .claim_session_input(epoch, chat, ExpectedHead::Any)
            .unwrap();
        let ClaimOutcome::Claimed(claimed) = claimed else {
            panic!("{claimed:?}");
        };
        let settle = SettleAdmission {
            epoch,
            admission_id: &row.admission_id,
            generation: claimed.generation.unwrap(),
            outcome: TurnOutcome::Completed,
            stop_note: None,
            result: None,
        };
        store.settle_session_input(settle).unwrap().0
    }

    /// The steps are those of `tests/gateway/test_webhook_session_close.py` in Hermes.
    #[test]
    fn a_delivery_ends_only_the_chat_of_its_own_turn() {
        let (_home, mut store) = store_with(&["first", "next"]);
        let epoch = store.begin_epoch("owner-1").unwrap();
        let chat = SessionId::new("first").unwrap();
        let first = settled(&mut store, epoch, &chat, "d1");
        assert_eq!(
            store.reader().unwrap().open_webhook_deliveries().unwrap(),
            std::slice::from_ref(&first)
        );
        assert!(
            !store.end_webhook_chat(epoch + 1, &first).unwrap(),
            "another gateway has the chat"
        );

        let newer = settled(&mut store, epoch, &chat, "d2");
        assert!(
            !store.end_webhook_chat(epoch, &first).unwrap(),
            "a later turn was there"
        );
        assert_eq!(end_of(&store, "first"), None);

        let payload = Json::from(json!({"text": "Two"}));
        let waiting = NewAdmission {
            epoch,
            principal_id: "messaging:hook",
            session_id: &chat,
            request_id: "d3",
            payload: &payload,
            intent: AdmissionIntent::Queue,
            api: None,
        };
        store.admit_session_input(waiting).unwrap();
        assert!(
            !store.end_webhook_chat(epoch, &newer).unwrap(),
            "a message waits"
        );
        change(
            &mut store,
            "DELETE FROM session_admissions WHERE request_id = 'd3'",
        );

        assert!(store.end_webhook_chat(epoch, &newer).unwrap());
        assert!(
            !store.end_webhook_chat(epoch, &newer).unwrap(),
            "it ended before"
        );
        assert_eq!(end_of(&store, "first").as_deref(), Some("webhook_complete"));
        assert_eq!(end_of(&store, "next"), None);
        assert_eq!(
            store.reader().unwrap().open_webhook_deliveries().unwrap(),
            []
        );
    }

    /// A message of the gateway itself in the chat of a webhook is no second delivery. The case is that of
    /// `test_later_automation_completion_keeps_original_destination_resolvable` in Hermes.
    #[test]
    fn a_message_of_the_gateway_is_no_delivery() {
        let (_home, mut store) = store_with(&["first"]);
        let epoch = store.begin_epoch("owner-1").unwrap();
        let chat = SessionId::new("first").unwrap();
        let first = settled(&mut store, epoch, &chat, "d1");
        settled(&mut store, epoch, &chat, "process:abc:1");
        change(
            &mut store,
            "UPDATE session_admissions SET payload_json = json_set(payload_json, '$.native_text_v1.automation', 1)
             WHERE request_id = 'process:abc:1'",
        );
        let found = store.reader().unwrap().webhook_deliveries("d1").unwrap();
        assert_eq!(found, [first.payload]);
        assert_eq!(
            store.reader().unwrap().webhook_deliveries("d2").unwrap(),
            []
        );
    }

    /// `session_for_origin` in Hermes.
    #[test]
    fn a_message_finds_the_chat_that_it_went_to() {
        let (_home, mut store) =
            store_with(&["old", "new", "ended", "topic", "ann", "bob", "none"]);
        let rows = [
            ("old", "42", "NULL", "'7'", 1),
            ("new", "42", "''", "' 7 '", 2),
            ("ended", "42", "NULL", "'7'", 3),
            ("topic", "42", "'5'", "'7'", 4),
            ("ann", "-100", "NULL", "'1'", 1),
            ("bob", "-100", "NULL", "'2'", 2),
            ("none", "", "NULL", "'7'", 5),
        ];
        for (id, chat, thread, user, started) in rows {
            change(
                &mut store,
                &format!(
                    "UPDATE sessions SET source = 'telegram', session_key = id, chat_id = '{chat}', thread_id = {thread},
                     user_id = {user}, started_at = {started} WHERE id = '{id}'"
                ),
            );
        }
        change(
            &mut store,
            "UPDATE sessions SET ended_at = 9 WHERE id = 'ended'",
        );
        let reader = store.reader().unwrap();
        let found = |platform, chat_id, thread_id| {
            let origin = Origin {
                platform,
                chat_id,
                thread_id,
            };
            reader
                .chat_of_origin(origin)
                .unwrap()
                .map(|id| id.to_string())
        };
        assert_eq!(found("Telegram", "42", "").as_deref(), Some("new"));
        assert_eq!(found("telegram", "42", "5").as_deref(), Some("topic"));
        assert_eq!(found("telegram", "42", "6"), None);
        assert_eq!(found("email", "42", ""), None);
        assert_eq!(
            found("telegram", "-100", ""),
            None,
            "two persons talk there"
        );
        assert_eq!(found("telegram", "", ""), None);
    }
}
