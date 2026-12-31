//! What a chat writes into its own row in `state.db` beside its messages: the tokens that the model server counted, what
//! the agent does now, the model server of the last turn, and how the last client left.

use std::{sync::Arc, time::Duration};

use ferrmes_prompt::CountedAnswer;
use ferrmes_storage::{LocalChat, Reader, Store};
use ferrmes_tools::json_fmt::{compact_ascii_json, sorted_ascii_json};
use ferrmes_types::{Json, JsonObject, SessionId as SavedId, Timestamp};
use serde_json::{Map, Value, json};
use sha2::{Digest, Sha256};
use tokio::{task::JoinHandle, time::Instant};

use super::{
    Session,
    lost::{boundary, log_abandoned},
};
use crate::gateway::{
    config::Route,
    ids::{SessionId, random_hex},
    llm::{Answered, Ending, LlmError, Message, Role},
    storage::Storage,
    usage::TokenUsage,
};

/// The shortest time between two stamps of an activity in the file, as in Hermes.
const BETWEEN_STAMPS: Duration = Duration::from_secs(60);

/// The reasons of a close that nobody asked for. Hermes: `ORPHAN_REASONS` in `gateway/session_viewer_close.py`.
const ORPHAN_REASONS: [&str; 2] = ["ws_orphan_reap", "startup_orphan_reap"];

/// When the file got the last stamp of an activity, and the task that wrote it.
#[derive(Default)]
pub(super) struct Activity {
    stamped: Option<Instant>,
    pub(super) last: String,
    task: Option<JoinHandle<()>>,
}

/// The last client closed the chat. The chat ends when it has no more work.
pub(super) struct Close {
    reason: String,
    /// The note in the file. It has a name of its own, so that a later close does not lose its note.
    record: String,
}

impl Close {
    fn new(reason: &str, next: Option<&SessionId>) -> Self {
        let mut record = Map::from_iter([
            ("op".to_owned(), Value::from(random_hex())),
            ("reason".to_owned(), reason.into()),
        ]);
        if let Some(next) = next {
            record.insert("reset_to".to_owned(), next.to_string().into());
        }
        Self {
            reason: reason.to_owned(),
            record: Json::from(Value::from(record)).to_string(),
        }
    }

    /// Reads a note. An older Hermes wrote only the reason.
    fn reason_in(record: &str) -> String {
        let fields = serde_json::from_str::<Map<String, Value>>(record).ok();
        let reason = fields.and_then(|mut fields| match fields.remove("reason") {
            Some(Value::String(reason)) => Some(reason),
            _ => None,
        });
        reason.unwrap_or_else(|| record.to_owned())
    }

    /// Whether the clients went away without closing the chat.
    pub(super) fn is_of_orphan(&self) -> bool {
        ORPHAN_REASONS.contains(&&*self.reason)
    }
}

/// Ends the chats that their last clients closed, and that the gateway before this one could not end. No client may be
/// there yet, because a client that opens a chat again keeps it.
///
/// Hermes: `rearm_persisted_closes` in `gateway/session_viewer_close.py`.
pub(in crate::gateway) async fn finish_old_closes(storage: &Storage) {
    let closes = match storage.read(Reader::open_closes).await {
        Ok(closes) => closes,
        Err(problem) => {
            tracing::warn!(
                target: "gateway.session_viewer_close",
                "Stored closes not read: {}",
                problem.log_message(),
            );
            return;
        }
    };
    for (chat, record) in closes {
        let id = chat.clone();
        let end = async {
            let read = move |reader: &Reader| {
                let lost = reader.lost_turns(Some(&id))?;
                Ok((reader.open_local(&id)?, lost))
            };
            let (LocalChat::Found { parts, .. }, lost) = storage.read(read).await? else {
                return Ok(());
            };
            let Some(newest) = parts.into_iter().next_back() else {
                return Ok(());
            };
            let reason = Close::reason_in(&record);
            // Nobody closed the chat, so the lost turn waits for its person.
            if !lost.is_empty() && ORPHAN_REASONS.contains(&&*reason) {
                return Ok(());
            }
            let work = move |store: &mut Store| {
                for turn in lost {
                    let (admission, generation) = (&turn.admission, turn.generation);
                    store.end_lost_turn(&chat, &newest.id, admission, generation, &boundary())?;
                    log_abandoned(admission, chat.as_str());
                }
                store.end_session(&newest.id, &reason)?;
                store.forget_close(&chat, &record)
            };
            storage.write(work).await
        };
        if let Err(problem) = end.await {
            // The note stays for the next start.
            tracing::warn!(
                target: "gateway.session_viewer_close",
                "A stored close is left in place: {}",
                problem.log_message(),
            );
        }
    }
}

impl Session {
    /// Says what the running turn does now. The file gets it only once in a while.
    ///
    /// Hermes: `_touch_activity` in `agent/activity_tracking.py`.
    pub(in crate::gateway) fn does(&self, what: impl FnOnce() -> String) {
        let mut state = self.state();
        let what = what();
        state.activity.last.clone_from(&what);
        let now = Instant::now();
        let is_too_soon = |last: Instant| now.duration_since(last) < BETWEEN_STAMPS;
        if state.activity.stamped.is_some_and(is_too_soon) {
            return;
        }
        state.activity.stamped = Some(now);
        let (part, at) = (state.part.id.clone(), Timestamp::now());
        let storage = Arc::clone(&self.storage);
        state.activity.task = Some(tokio::spawn(async move {
            let stamp = move |store: &mut Store| store.stamp_activity(&part, at, &what);
            if let Err(problem) = storage.write(stamp).await {
                tracing::debug!(
                    target: "agent.activity_tracking",
                    "session activity heartbeat write failed (ignored): {}",
                    problem.log_message(),
                );
            }
        }));
    }

    /// Says that no turn runs any more.
    pub(super) async fn does_nothing(&self) {
        let (task, part) = {
            let mut state = self.state();
            (state.activity.task.take(), state.part.id.clone())
        };
        // The stamp must not come after this.
        if let Some(task) = task {
            task.await.ok();
        }
        let clear = move |store: &mut Store| store.clear_activity(&part);
        if let Err(problem) = self.storage.write(clear).await {
            tracing::debug!(
                target: "agent.activity_tracking",
                "session activity labels not cleared (ignored): {}",
                problem.log_message(),
            );
        }
    }

    /// Notes how many tokens the model server counted for the messages up to now.
    ///
    /// Hermes: `persist_usage_anchor` in `agent/usage_anchor.py`.
    pub(super) async fn save_anchor(&self, answered: &Result<Answered, LlmError>, route: &Route) {
        let Ok(answer) = answered else {
            return;
        };
        let Some(usage) = answer.usage.filter(|usage| usage.prompt_tokens > 0) else {
            return;
        };
        if answer.ending != Ending::Finished {
            return;
        }
        let Some(messages) = self.with_turn(|turn| turn.counted_messages()) else {
            return;
        };
        let asked = json!({
            "model": route.model, "provider": route.provider, "base_url": route.base_url,
        });
        let part = self.part();
        let save = move |store: &mut Store| {
            let changes = JsonObject::from_iter([
                ("_usage_anchor".into(), Json::from(anchor(usage, &messages))),
                ("_context_route".into(), Json::from(asked)),
            ]);
            store.change_model_config(&part, &changes)
        };
        if let Err(problem) = self.storage.write(save).await {
            tracing::debug!(
                target: "agent.usage_anchor",
                "usage anchor persist failed: {}",
                problem.log_message(),
            );
        }
    }

    /// Notes the model server that the turn used.
    ///
    /// Hermes: `_sync_session_model_from_agent` in `gateway/run_turn_prepare.py`.
    pub(super) async fn save_runtime(&self) {
        let Ok(route) = &self.about.route else {
            return;
        };
        let runtime = json!({
            "provider": route.provider, "base_url": route.base_url, "api_mode": "chat_completions",
            "model": route.model, "fallback_active": false,
        });
        let Some(runtime) = Json::from(runtime).to_object() else {
            return;
        };
        let (part, model) = (self.part(), route.model.clone());
        let save = move |store: &mut Store| store.set_runtime(&part, &runtime, &model);
        if let Err(problem) = self.storage.write(save).await {
            tracing::debug!(
                target: "gateway.run",
                "Failed to sync gateway session model metadata: {}",
                problem.log_message(),
            );
        }
    }

    /// The last client closed the chat for this reason, maybe for the chat `next`. The chat ends now, or after its work.
    /// Returns whether messages can go on now. The caller then runs [`Session::work`].
    ///
    /// Hermes: `close_viewer_session` in `gateway/session_viewer_close.py`.
    pub(in crate::gateway) async fn close(&self, reason: &str, next: Option<&SessionId>) -> bool {
        let close = Arc::new(Close::new(reason, next));
        {
            let mut state = self.state();
            if !state.watchers.is_empty() {
                return false;
            }
            state.close = Some(Arc::clone(&close));
        }
        let (chat, note) = (self.about.saved_id.clone(), close.record.clone());
        let work = move |store: &mut Store| store.note_close(&chat, &note);
        if let Err(problem) = self.storage.write(work).await {
            tracing::warn!(
                target: "gateway.session_viewer_close",
                "Viewer close of {} not stored: {}",
                self.about.id,
                problem.log_message(),
            );
        }
        let is_closing = {
            let state = self.state();
            let pending = state.close.as_ref();
            pending.is_some_and(|pending| Arc::ptr_eq(pending, &close))
        };
        if is_closing {
            self.finish_close().await
        } else {
            self.forget_close(&close).await;
            false
        }
    }

    /// Ends a chat that its last client closed, if it has no more work and nobody opened it again. A lost turn holds it no
    /// more: returns whether messages waited for that and can go on now.
    ///
    /// Hermes: `settle_viewer_close` in `gateway/session_viewer_close.py`.
    pub(super) async fn finish_close(&self) -> bool {
        let (pending, had_lost_turn) = {
            let state = self.state();
            (state.close.clone(), state.has_lost_turn())
        };
        let Some(pending) = pending else {
            return false;
        };
        if !self.discard_for(&pending).await {
            return false;
        }
        let (close, part) = {
            let mut state = self.state();
            if state.has_worker || state.is_claimed || state.has_waiting_message() {
                return had_lost_turn && !state.has_worker;
            }
            let Some(close) = state.close.take() else {
                return false;
            };
            (close, state.part.id.clone())
        };
        let (id, reason) = (part.clone(), close.reason.clone());
        let end = move |store: &mut Store| store.end_session(&id, &reason);
        match self.storage.write(end).await {
            Ok(()) => self.forget_close(&close).await,
            // The next start of the gateway ends the chat, because the note stays.
            Err(problem) => tracing::warn!(
                target: "gateway.session_acp_lifecycle",
                "local session {} not ended: {}",
                self.about.id,
                problem.log_message(),
            ),
        }
        if !self.state().watchers.is_empty() {
            self.open_again(part).await;
        }
        false
    }

    /// A client opened the chat while it ended.
    async fn open_again(&self, part: SavedId) {
        let open = move |store: &mut Store| store.open_session_again(&part);
        if let Err(problem) = self.storage.write(open).await {
            tracing::warn!(
                target: "gateway.session_acp_lifecycle",
                "local session {} not opened again: {}",
                self.about.id,
                problem.log_message(),
            );
        }
    }

    /// Hermes: `forget_persisted_close` in `gateway/session_viewer_close.py`.
    pub(super) async fn forget_close(&self, close: &Close) {
        let (chat, record) = (self.about.saved_id.clone(), close.record.clone());
        let forget = move |store: &mut Store| store.forget_close(&chat, &record);
        if let Err(problem) = self.storage.write(forget).await {
            tracing::info!(
                target: "gateway.session_viewer_close",
                "Stored close for {} left in place: {}",
                self.about.id,
                problem.log_message(),
            );
        }
    }
}

/// The tokens that the model server counted, with a mark for the messages that it counted. The mark tells later whether
/// the chat still begins with them.
///
/// Hermes: `capture_usage_anchor` in `agent/usage_anchor.py`.
fn anchor(usage: TokenUsage, messages: &[Message]) -> Value {
    let marks: Vec<_> = messages
        .iter()
        .map(|message| (role(message), mark(message)))
        .collect();
    let last = marks.last();
    let all: Value = marks
        .iter()
        .map(|(role, mark)| json!([role, mark]))
        .collect();
    json!({
        "prompt_tokens": usage.prompt_tokens,
        "completion_tokens": usage.completion_tokens,
        "base_count": marks.len(),
        "base_last_role": last.map(|(role, _)| role),
        "base_last_fp": last.map(|(_, mark)| mark),
        "base_prefix_fp": sha256(&compact_ascii_json(&Json::from(all))),
    })
}

/// The last answer that the model server counted. `None` if `messages` do not begin with those of its request.
///
/// Hermes: `anchored_reading` in `agent/usage_anchor.py`.
pub(super) fn counted_answer(anchor: &Value, messages: &[Message]) -> Option<CountedAnswer> {
    let number = |name| anchor.get(name).and_then(Value::as_u64);
    let count = usize::try_from(number("base_count")?).ok()?;
    let usage = TokenUsage {
        prompt_tokens: number("prompt_tokens")?,
        completion_tokens: number("completion_tokens").unwrap_or_default(),
        ..TokenUsage::default()
    };
    let now = self::anchor(usage, messages.get(..count)?);
    let is_same = |name| anchor.get(name) == now.get(name);
    ["base_last_role", "base_last_fp", "base_prefix_fp"]
        .into_iter()
        .all(is_same)
        .then_some(CountedAnswer {
            prompt_tokens: usage.prompt_tokens,
            completion_tokens: usage.completion_tokens,
            messages: count,
        })
}

/// Hermes: `message_fingerprint` in `agent/usage_anchor.py`.
fn mark(message: &Message) -> String {
    let mut fields = Map::from_iter([("role".to_owned(), Value::from(role(message)))]);
    // Hermes removes the space around the texts of both sides when it reads them again.
    let stored = match message.role {
        Role::Tool => &*message.stored,
        Role::User | Role::Assistant => message.stored.trim(),
    };
    if !message.is_null {
        fields.insert("content".to_owned(), stored.into());
        if *message.content != *stored && message.role != Role::Tool {
            fields.insert("api_content".to_owned(), (*message.content).into());
        }
    }
    for name in ["tool_call_id", "tool_calls"] {
        if let Some(value) = message.of_tools.get(name) {
            fields.insert(name.to_owned(), value.clone());
        }
    }
    let fields = Json::from(Value::from(fields));
    sha256(&compact_ascii_json(&sorted_ascii_json(&fields)))
}

fn role(message: &Message) -> &'static str {
    match message.role {
        Role::User => "user",
        Role::Assistant => "assistant",
        Role::Tool => "tool",
    }
}

fn sha256(text: &str) -> String {
    base16ct::lower::encode_string(&Sha256::digest(text.as_bytes()))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Hermes: `TestAnchorInvalidation` in `tests/agent/test_usage_anchor.py`. The number of
    /// the model server says nothing about a chat with other messages.
    #[test]
    fn only_the_counted_messages_have_a_number() {
        let chat = |texts: &[&str]| -> Vec<Message> {
            texts
                .iter()
                .map(|text| Message::asked(text, None))
                .collect()
        };
        let usage = TokenUsage {
            prompt_tokens: 4120,
            completion_tokens: 60,
            ..TokenUsage::default()
        };
        let saved = anchor(usage, &chat(&["Hello", "Again"]));
        let found = |texts: &[&str]| counted_answer(&saved, &chat(texts));
        let counted = CountedAnswer {
            prompt_tokens: 4120,
            completion_tokens: 60,
            messages: 2,
        };
        assert_eq!(found(&["Hello", "Again"]), Some(counted));
        assert_eq!(found(&["Hello", "Again", "More"]), Some(counted));
        assert_eq!(found(&["Hello"]), None);
        assert_eq!(found(&["Hello", "Other"]), None);
        assert_eq!(found(&["A summary", "Again"]), None);
    }
}
