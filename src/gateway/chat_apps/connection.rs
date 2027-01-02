//! One connection of a chat app, and the work that waits to send through it.

use std::{
    any::Any,
    collections::{HashMap, HashSet},
    ops::Deref,
    sync::{Arc, Mutex, MutexGuard, PoisonError},
};

use ferrmes_channels::{
    Channel, ChatKind, MessageEvent, MessageKind, RawMessage, Recipient, RelayChannel, SendError,
    SendResult, SessionSource, Streaming, TextUnit, credential_fingerprint, split as split_text,
};
use serde_json::Value;
use tokio_util::{
    sync::{CancellationToken, WaitForCancellationFuture},
    task::{TaskTracker, task_tracker::TaskTrackerToken},
};
use tracing::debug;

use crate::gateway::stream_consumer::StreamAdapter;

pub(crate) struct Connection {
    pub(super) channel: Arc<dyn Channel>,
    pub(super) waiters: Waiters,
    /// What a saved message knows of the account of this connection.
    pub(super) connector: String,
    /// What the bot does now in a chat, for a chat app whose line "typing…" shows a text.
    doing: Mutex<HashMap<String, String>>,
    /// The chats without the line "typing…", because a command waits there for a yes (`_typing_paused`).
    paused: Mutex<HashSet<String>>,
}

impl Connection {
    /// `token` is the one in the settings of the app. Hermes takes it when the channel itself has none.
    pub(super) fn new(channel: Arc<dyn Channel>, token: Option<&str>) -> Self {
        let connector = channel
            .token_fingerprint()
            .or_else(|| credential_fingerprint(token?))
            .unwrap_or_else(|| format!("adapter:{}:", channel.platform().as_str()));
        Self {
            channel,
            connector,
            waiters: Waiters::default(),
            doing: Mutex::default(),
            paused: Mutex::default(),
        }
    }

    /// The name in the log lines of this connection.
    pub(super) fn log_name(&self) -> &'static str {
        self.channel.platform().log_name()
    }
}

impl Deref for Connection {
    type Target = dyn Channel;

    fn deref(&self) -> &Self::Target {
        &*self.channel
    }
}

impl Connection {
    /// A relay serves several chat apps through one connection, so what it can do differs between its chats.
    pub(super) fn relay(&self) -> Option<&RelayChannel> {
        (&*self.channel as &dyn Any).downcast_ref()
    }

    /// Notes what the next line "typing…" in this chat says (`set_status_text`).
    pub(super) fn set_doing(&self, chat_id: &str, doing: Option<String>) {
        let mut all = self.doing.lock().unwrap_or_else(PoisonError::into_inner);
        match doing {
            Some(doing) => all.insert(chat_id.to_owned(), doing),
            None => all.remove(chat_id),
        };
    }

    fn paused(&self) -> MutexGuard<'_, HashSet<String>> {
        self.paused.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// No line "typing…" comes in this chat until [`Self::resume_typing`] (`pause_typing_for_chat`).
    pub(super) fn pause_typing(&self, chat_id: &str) {
        self.paused().insert(chat_id.to_owned());
    }

    /// The agent works on in this chat (`resume_typing_for_chat`).
    pub(super) fn resume_typing(&self, chat_id: &str) {
        self.paused().remove(chat_id);
    }

    pub(super) fn is_typing_paused(&self, chat_id: &str) -> bool {
        self.paused().contains(chat_id)
    }

    pub(super) async fn send_typing(&self, to: &Recipient) {
        let Some(relay) = self.relay() else {
            return self.channel.send_typing(to).await;
        };
        let doing = {
            let all = self.doing.lock().unwrap_or_else(PoisonError::into_inner);
            all.get(&to.chat_id).cloned()
        };
        relay.typing(to, doing.as_deref()).await;
    }

    /// The place of the line "typing…" for the whole turn.
    pub(super) fn typing_place(&self, to: Recipient) -> Recipient {
        match self.relay() {
            Some(relay) => relay.typing_place(to),
            None => to,
        }
    }

    /// Tells a relay who wrote last in this chat, because it learns that only from a new message and its connector
    /// refuses an answer without it (`prime_revived_egress` in `gateway/delivery.py`).
    pub(super) fn prime(&self, source: &SessionSource) {
        if let Some(relay) = self.relay() {
            let event = MessageEvent::new(source.clone(), "", MessageKind::Text, RawMessage::None);
            relay.prime_routing_cache(&event);
        }
    }

    /// The place of the last answer of a turn, for the person of that turn.
    pub(super) fn answer_place(&self, source: &SessionSource, to: Recipient) -> Recipient {
        match self.relay() {
            Some(relay) => relay.answer_place(source, to),
            None => to,
        }
    }

    /// Whether the chat can lose the end of this text although the message arrives (`send_cannot_prove_whole`). A
    /// connector splits a long text and does not say if each part arrived.
    pub(super) fn cuts_off_in(&self, chat_id: &str, text: &str) -> bool {
        if self.relay().is_none() {
            return self.channel.cuts_off(text);
        }
        let chat = self.streaming_in(chat_id);
        chat.unit.length(text) > chat.longest_message
    }

    /// What a text that grows in this chat can do.
    pub(super) fn streaming_in(&self, chat_id: &str) -> Streaming {
        let relay = self.relay();
        relay.map_or_else(
            || self.channel.streaming(),
            |relay| relay.streaming_in(chat_id),
        )
    }
}

impl StreamAdapter for Connection {
    fn supports_draft_streaming(&self, chat_id: &str, chat_type: ChatKind) -> bool {
        match self.relay() {
            Some(relay) => relay.supports_draft_streaming(chat_id),
            None => self.channel.supports_draft_streaming(chat_type),
        }
    }

    async fn send_draft(&self, to: &Recipient, draft_id: i64, text: &str) -> SendResult {
        match self.relay() {
            Some(relay) => {
                let metadata = RelayChannel::metadata(to);
                relay
                    .send_draft(&to.chat_id, draft_id, text, metadata)
                    .await
            }
            None => self.channel.send_draft(to, draft_id, text).await,
        }
    }

    async fn send(&self, to: &Recipient, text: &str) -> SendResult {
        self.channel.send(to, text).await
    }

    async fn edit_message(
        &self,
        to: &Recipient,
        message_id: &str,
        text: &str,
        finalize: bool,
    ) -> SendResult {
        let channel = &self.channel;
        channel.edit_message(to, message_id, text, finalize).await
    }

    async fn delete_message(&self, chat_id: &str, message_id: &str) -> bool {
        self.channel.delete_message(chat_id, message_id).await
    }

    async fn delete_message_confirmed(&self, chat_id: &str, message_id: &str) -> bool {
        let channel = &self.channel;
        channel.delete_message_confirmed(chat_id, message_id).await
    }

    fn supports_delete(&self) -> bool {
        self.relay().is_some() || self.channel.streaming().can_delete
    }

    fn max_message_length(&self, chat_id: &str) -> usize {
        self.streaming_in(chat_id).longest_message
    }

    fn text_unit(&self, chat_id: &str) -> TextUnit {
        self.streaming_in(chat_id).unit
    }

    fn streaming_overflow_limit(&self) -> Option<usize> {
        self.channel.streaming().overflow_limit
    }

    fn split_first(&self, text: &str, limit: usize, unit: TextUnit) -> Vec<String> {
        split_text(text, limit, unit)
    }

    fn requires_edit_finalize(&self) -> bool {
        self.channel.streaming().needs_last_edit
    }

    fn prefers_fresh_final_streaming(&self, text: &str, chat_id: &str) -> Option<bool> {
        let relay = self.relay()?;
        Some(relay.prefers_fresh_final_streaming(text, &Value::Null, Some(chat_id)))
    }

    fn fallback_on_final_edit_flood(&self) -> bool {
        self.channel.streaming().falls_back_at_flood
    }

    fn resend_final_on_empty_stream_fallback(&self) -> bool {
        self.channel.streaming().resends_last
    }

    fn stream_is_message(&self, chat_id: &str) -> bool {
        self.relay()
            .is_some_and(|relay| relay.stream_is_message(chat_id))
    }

    async fn abandon_open_draft(&self, to: &Recipient, text: &str) {
        if let Some(relay) = self.relay() {
            let metadata = RelayChannel::metadata(to);
            if let Err(error) = relay.abandon_open_draft(&to.chat_id, text, metadata).await {
                debug!(target: "gateway.stream_consumer", "abandon_open_draft failed (best-effort): {error}");
            }
        }
    }

    async fn resume_partial_send(&self, to: &Recipient, error: &SendError) -> Option<SendResult> {
        self.channel.resume_partial_send(to, error).await
    }
}

/// The gateway work that waits to send through one connection (`_background_tasks` of an adapter in
/// `gateway/platforms/base.py` of Hermes Agent v1.0.8).
///
/// A turn outlives the connection that its message came from, and only this wait ends with the connection.
#[derive(Default)]
pub(super) struct Waiters {
    ended: CancellationToken,
    running: TaskTracker,
}

impl Waiters {
    /// Counts one piece of work until the token is dropped. [`Self::end`] waits for it.
    pub(super) fn token(&self) -> TaskTrackerToken {
        self.running.token()
    }

    /// Ends the wait of everything that waits now, and returns when each one let go (`cancel_background_tasks`).
    pub(super) async fn end(&self) {
        self.ended.cancel();
        self.running.close();
        self.running.wait().await;
    }

    pub(super) fn have_ended(&self) -> bool {
        self.ended.is_cancelled()
    }

    /// Resolves when [`Self::end`] starts.
    pub(super) fn ended(&self) -> WaitForCancellationFuture<'_> {
        self.ended.cancelled()
    }
}
