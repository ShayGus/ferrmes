//! One connection of a chat app, and the work that waits to send through it.

use std::{ops::Deref, sync::Arc};

use ferrmes_channels::{
    Channel, ChatKind, Recipient, SendError, SendResult, TextUnit, credential_fingerprint,
    split as split_text,
};
use tokio_util::{
    sync::{CancellationToken, WaitForCancellationFuture},
    task::{TaskTracker, task_tracker::TaskTrackerToken},
};

use crate::gateway::stream_consumer::StreamAdapter;

pub(crate) struct Connection {
    pub(super) channel: Arc<dyn Channel>,
    pub(super) waiters: Waiters,
    /// What a saved message knows of the account of this connection.
    pub(super) connector: String,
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

impl StreamAdapter for Connection {
    fn supports_draft_streaming(&self, _chat_id: &str, chat_type: ChatKind) -> bool {
        self.channel.supports_draft_streaming(chat_type)
    }

    async fn send_draft(&self, to: &Recipient, draft_id: i64, text: &str) -> SendResult {
        self.channel.send_draft(to, draft_id, text).await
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
        self.channel.streaming().can_delete
    }

    fn max_message_length(&self, _chat_id: &str) -> usize {
        self.channel.streaming().longest_message
    }

    fn text_unit(&self) -> TextUnit {
        self.channel.streaming().unit
    }

    fn streaming_overflow_limit(&self) -> Option<usize> {
        self.channel.streaming().overflow_limit
    }

    fn split_first(&self, text: &str, limit: usize) -> Vec<String> {
        split_text(text, limit, self.text_unit())
    }

    fn requires_edit_finalize(&self) -> bool {
        self.channel.streaming().needs_last_edit
    }

    fn fallback_on_final_edit_flood(&self) -> bool {
        self.channel.streaming().falls_back_at_flood
    }

    fn resend_final_on_empty_stream_fallback(&self) -> bool {
        self.channel.streaming().resends_last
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
