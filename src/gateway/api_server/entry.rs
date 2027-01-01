//! What `state.db` says about the chat of a route: which part of it goes on, and how its last turn ended.
//!
//! Hermes: `restore_api_session` in `gateway/session_api.py`, and `gateway/run_turn_persistence.py` (MIT, see
//! test-kit/HERMES-LICENSE).

use ferrmes_types::{Json, Message, SessionId as SavedId, StoredMessage};
use serde_json::{Map, Value};
use tracing::{debug, warn};

use super::turns::{ApiRefusal, now, source_of};
use crate::gateway::{
    Gateway,
    chat_apps::{self, AFTER_STOP, Interruption, last_message_info, wrap_fresh_tool_tail},
    session::{EndOfTurn, scope_in},
    storage::StorageError,
};

const RUN: &str = "gateway.run";

/// The place of the entry of an API chat. The entry that the gateway made for the chat itself has an empty scope, and no
/// turn changes it.
#[derive(Clone)]
pub(super) struct Entry {
    route: String,
    scope: String,
}

/// What the entry said when the turn began.
pub(super) struct Begun {
    /// The part of the chat that goes on.
    pub(super) part: SavedId,
    saved: Value,
    /// The part is a new one, because too many stops in a row cut off the turns of the last one.
    is_after_stop: bool,
    /// Shows a later start of the gateway that this turn did not end.
    token: Option<String>,
    /// See [`ApiTurns::leave_place`](super::turns::ApiTurns::leave_place).
    pub(super) has_no_place: bool,
}

/// Who has the place of a chat.
enum Holder {
    TheChat,
    /// A chat that came there without a request of a program.
    Replacement(SavedId),
    AnotherChat,
}

impl Entry {
    pub(super) fn of(gateway: &Gateway, route: String) -> Self {
        Self {
            route,
            scope: scope_in(gateway.home.path()),
        }
    }

    /// Checks that the route leads to the chat `id`. `own` is the entry that the chat got first.
    pub(super) async fn check(
        &self,
        gateway: &Gateway,
        id: &SavedId,
        own: &Value,
    ) -> Result<(), ApiRefusal> {
        let (asked, place) = (id.clone(), self.clone());
        let holder = gateway.storage.read(move |db| {
            let found = db.routing_entry(&place.route, &place.scope)?;
            let Some(holder) = found.and_then(|found| part_of(&parsed(&found.entry_json))) else {
                return Ok(Holder::TheChat);
            };
            let is_the_chat = holder == db.compression_tip(&asked)?
                || db.logical_owner(&holder)? == db.logical_owner(&asked)?;
            Ok(if is_the_chat {
                Holder::TheChat
            } else if db.api_binding(&holder)?.is_none() {
                Holder::Replacement(holder)
            } else {
                Holder::AnotherChat
            })
        });
        match holder.await? {
            Holder::TheChat => Ok(()),
            Holder::AnotherChat => Err(ApiRefusal::because("admission_conflict")),
            Holder::Replacement(holder) => {
                warn!(
                    target: "gateway.session_api",
                    "API route of {id} taken back from heal replacement {holder}"
                );
                self.write(gateway, self.first(id, id, own)).await?;
                Ok(())
            }
        }
    }

    /// The entry of a chat before its first turn. `own` is the same one in the order of its names, as the chat got it.
    fn first(&self, id: &SavedId, part: &SavedId, own: &Value) -> Value {
        let made = chat_apps::entry_of_program(&self.route, &source_of(id.as_str()), part);
        let mut entry = made.map_or(Value::Null, |(_, entry)| entry);
        for time in ["created_at", "updated_at"] {
            if let Some(time_of_own) = own.get(time) {
                entry[time] = time_of_own.clone();
            }
        }
        entry
    }

    async fn write(&self, gateway: &Gateway, entry: Value) -> Result<(), StorageError> {
        let (place, text) = (self.clone(), Json::from(entry));
        let written = gateway.storage.write(move |store| {
            store.upsert_routing_entry(&place.route, &place.scope, text.as_str(), now())
        });
        written.await
    }

    /// The turn of the chat `id` begins in its part `part`.
    pub(super) async fn begin(
        &self,
        gateway: &Gateway,
        id: &SavedId,
        part: SavedId,
    ) -> Result<Begun, StorageError> {
        let (asked, place) = (id.clone(), self.clone());
        let read = gateway.storage.read(move |db| {
            let found = db.routing_entry(&place.route, &place.scope)?;
            Ok((found, db.api_binding(&asked)?))
        });
        let (found, receipt) = read.await?;
        let mut saved = found.map_or(Value::Null, |found| parsed(&found.entry_json));
        if let Some((part, saved)) = self.leave_suspended(gateway, id, &saved).await? {
            let token = self.mark(gateway).await;
            return Ok(Begun {
                part,
                saved,
                is_after_stop: true,
                token,
                has_no_place: false,
            });
        }
        if part_of(&saved).as_ref() != Some(&part) {
            let own = receipt.as_ref().and_then(|receipt| receipt.get("entry"));
            let own = own.map_or(Value::Null, |own| parsed(own.as_str()));
            saved = self.first(id, &part, &own);
            self.write(gateway, saved.clone()).await?;
        }
        Ok(Begun {
            part,
            saved,
            is_after_stop: false,
            token: self.mark(gateway).await,
            has_no_place: false,
        })
    }

    /// The new part of a chat that goes on no more, and its entry. The route leads there until the next request.
    async fn leave_suspended(
        &self,
        gateway: &Gateway,
        id: &SavedId,
        saved: &Value,
    ) -> Result<Option<(SavedId, Value)>, StorageError> {
        if saved["suspended"] != true {
            return Ok(None);
        }
        let source = source_of(id.as_str());
        let Some(open) = chat_apps::open_of_program(&self.route, &self.scope, &source) else {
            return Ok(None);
        };
        let opened = gateway
            .storage
            .write(move |store| store.open_channel_session(&open));
        let opened = opened.await?;
        if !opened.created {
            return Ok(None);
        }
        let mut entry = parsed(&opened.entry_json);
        entry["was_auto_reset"] = false.into();
        entry["auto_reset_reason"] = Value::Null;
        self.write(gateway, entry.clone()).await?;
        gateway.agent.approvals().clear_session(&self.route);
        gateway.last_models.forget(&self.route);
        gateway.api.leave_place(id);
        Ok(Some((opened.id, entry)))
    }

    /// Notes that a turn runs.
    async fn mark(&self, gateway: &Gateway) -> Option<String> {
        let place = self.clone();
        let marked = gateway
            .storage
            .write(move |store| store.mark_turn_active(&place.route, &place.scope, now()));
        marked.await.unwrap_or_else(|problem| {
            let problem = problem.log_message();
            warn!(target: RUN, "Could not persist active-turn marker for {}: {problem}", self.route);
            None
        })
    }

    /// The turn is over. `end`: how, if it ran.
    pub(super) async fn end(&self, gateway: &Gateway, begun: Begun, end: Option<&EndOfTurn>) {
        let is_good = end.is_some_and(chat_apps::should_clear_resume_pending);
        if is_good {
            chat_apps::clear_restart_failure_count(gateway.home.path(), &self.route);
        }
        let size = end.map(|end| end.context_tokens);
        let place = self.clone();
        let noted = gateway.storage.write(move |store| {
            store.change_routing_entry(&place.route, &place.scope, now(), |entry| {
                change(entry, is_good, size, begun.token.as_deref());
            })
        });
        if let Err(problem) = noted.await {
            debug!(target: RUN, "The end of a turn of {} is not in its entry: {problem}", self.route);
        }
    }
}

impl Begun {
    /// The turn of a chat that lost its place leaves the entry alone.
    pub(super) const fn without_place(part: SavedId) -> Self {
        Self {
            part,
            saved: Value::Null,
            is_after_stop: false,
            token: None,
            has_no_place: true,
        }
    }

    /// The messages of the chat, if [`Self::tell`] needs them. `brought`: the ones that the model gets instead.
    pub(super) async fn messages(
        &self,
        gateway: &Gateway,
        brought: Option<&[StoredMessage]>,
    ) -> Option<Vec<StoredMessage>> {
        if self.saved["resume_pending"] != true && !brought.is_none_or(ends_with_result) {
            return None;
        }
        let part = self.part.clone();
        let messages = gateway.storage.read(move |db| db.active_messages(&part));
        messages.await.ok().flatten()
    }

    /// What the model reads instead of `text` after a turn that a stop cut off, and what the chat keeps then.
    /// `messages` are those of the chat. `brought`: the ones that the model gets instead.
    /// `is_first`: the question does not follow the answer to another one of the same request.
    pub(super) fn tell(
        &self,
        gateway: &Gateway,
        messages: Option<&[StoredMessage]>,
        brought: Option<&[StoredMessage]>,
        text: &str,
        is_first: bool,
    ) -> Option<(String, String)> {
        if self.is_after_stop {
            return Some((format!("{text}\n\n{AFTER_STOP}"), text.to_owned()));
        }
        let told = Interruption {
            entry: &self.saved,
            last: messages,
            unanswered_in: if brought.is_some() {
                Some(&[])
            } else {
                messages
            },
            separates_overheard: false,
            window: chat_apps::freshness_window(gateway.home.path()),
            is_interactive: false,
        };
        let Some((for_model, for_history)) = told.note(text) else {
            let has_open_results = brought.map_or_else(
                || messages.is_some_and(|messages| last_message_info(messages).1),
                ends_with_result,
            );
            return (is_first && !told.is_marked() && has_open_results && told.is_recent())
                .then(|| (wrap_fresh_tool_tail(text), text.to_owned()));
        };
        let saved = for_history.unwrap_or_else(|| for_model.clone());
        Some((for_model, saved))
    }
}

fn ends_with_result(messages: &[StoredMessage]) -> bool {
    matches!(
        messages.last().map(|last| &last.body),
        Some(Message::Tool(_))
    )
}

fn change(entry: &mut Map<String, Value>, is_good: bool, size: Option<u64>, token: Option<&str>) {
    let mut set = |name: &str, value: Value| entry.insert(name.to_owned(), value);
    if let Some(size) = size {
        set("last_prompt_tokens", size.into());
    }
    if is_good {
        set("resume_pending", false.into());
        set("resume_reason", Value::Null);
        set("last_resume_marked_at", Value::Null);
    }
    if token.is_some() && entry.get("active_turn_token").and_then(Value::as_str) == token {
        entry.insert("active_turn_token".to_owned(), Value::Null);
        entry.insert("active_turn_started_at".to_owned(), Value::Null);
    }
}

fn parsed(text: &str) -> Value {
    serde_json::from_str(text).unwrap_or_default()
}

fn part_of(entry: &Value) -> Option<SavedId> {
    SavedId::new(entry["session_id"].as_str()?).ok()
}
