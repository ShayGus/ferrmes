//! Telegram Bot API adapter. Profile credentials, polling and webhook state,
//! pending prompts, media storage and reply indexing belong to one channel.

mod api;
pub(crate) mod control;
mod entities;
mod flood;
mod inbox;
mod incoming;
pub(super) mod markdown;
mod menu;
mod network;
mod outbound;
mod route;
mod runtime;
mod settings;
mod standalone;
mod status;
#[cfg(test)]
mod tests;
mod topics;
mod waiters;

use std::{
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
    },
    time::Duration,
};

use async_trait::async_trait;
use sha2::{Digest, Sha256};
use tokio::{
    sync::{Mutex, watch},
    time::{Instant, sleep},
};

use crate::python::strip;
use crate::{
    Channel, ChatInfo, ChatKind, CommandApproval, ConnectError, Connected, FileCache, Gateway,
    Image, Platform, Question, Recipient, ScopedLockOwner, SendError, SendResult, SlashConfirm,
};

use api::Api;
use control::Controls;
use inbox::Inbox;
use outbound::{Outbound, files::Media};
use runtime::{Link, Running};

pub use outbound::wav_frames;
pub use route::TelegramRoute;
pub use settings::TelegramSettings;
pub use topics::{TelegramTarget, TopicAbilities};
pub use waiters::Waiters;

struct Core {
    live_gates: tokio::sync::Mutex<settings::LiveGates>,
    settings: TelegramSettings,
    gateway: Arc<dyn Gateway>,
    cache: FileCache,
    output: Arc<Outbound>,
    controls: Controls,
    menu: menu::Menu,
    topics: Mutex<topics::Catalog>,
    statuses: status::Statuses,
    inbox: Arc<Inbox>,
    degraded: AtomicBool,
}

/// One Telegram bot attached to a gateway profile.
pub struct TelegramChannel {
    core: Arc<Core>,
    live: watch::Sender<Link>,
    running: Mutex<Option<Running>>,
    waiters: Waiters,
}

impl TelegramChannel {
    #[must_use]
    pub fn new(
        mut settings: TelegramSettings,
        gateway: Arc<dyn Gateway>,
        cache: FileCache,
    ) -> Self {
        settings.output.resolve_notifications(cache.home());
        let output = Arc::new(Outbound::new(
            cache.home(),
            &settings.token,
            settings.output.clone(),
            Arc::clone(&gateway),
        ));
        let core = Arc::new(Core {
            live_gates: tokio::sync::Mutex::new(settings::LiveGates::new(&settings.gates)),
            topics: Mutex::new(topics::Catalog::new(std::mem::take(&mut settings.direct))),
            settings,
            gateway,
            cache,
            output,
            controls: Controls::new(),
            menu: menu::Menu::default(),
            statuses: status::Statuses::default(),
            inbox: Arc::default(),
            degraded: AtomicBool::new(false),
        });
        Self {
            core,
            live: watch::Sender::new(Link::Offline),
            running: Mutex::default(),
            waiters: Waiters::default(),
        }
    }

    /// Grant a single explicit startup attempt permission to replace the
    /// verified owner. The gateway controls process intervention.
    pub fn allow_takeover(
        &self,
        replace: impl Fn(&ScopedLockOwner) -> bool + Send + Sync + 'static,
    ) {
        self.core.settings.lock.allow_takeover(replace);
    }

    /// The gateway work that waits to send through this connection.
    #[must_use]
    pub fn waiters(&self) -> &Waiters {
        &self.waiters
    }

    /// A short hash of the token that a log or a saved message may hold. `None`: there is no token
    /// (`_adapter_credential_fingerprint` in `gateway/run_adapters.py`).
    #[must_use]
    pub fn token_fingerprint(&self) -> Option<String> {
        let token = strip(&self.core.settings.token);
        if token.is_empty() {
            return None;
        }
        let digest = Sha256::digest(format!("hermes-mux:{token}"));
        Some(base16ct::lower::encode_string(&digest[..8]))
    }

    /// Transfer unadmitted input from a disconnected adapter to its successor.
    pub fn adopt_held_inbound(&self, previous: &Self) {
        self.core.inbox.take_from(&previous.core.inbox);
    }

    /// Whether updates already acknowledged to Telegram await gateway admission.
    #[must_use]
    pub fn holds_unadmitted_input(&self) -> bool {
        self.core.inbox.pending()
    }

    /// Send photos in groups and optionally retry refused photos individually.
    ///
    /// # Errors
    /// Returns an error if the channel is offline, the album is empty, or no images
    /// could be delivered. An unconfirmed group may already have been posted.
    pub async fn send_photo_album(
        &self,
        to: &Recipient,
        images: &[Image],
        pause: Duration,
        per_photo_fallback: bool,
    ) -> SendResult {
        self.core
            .images(
                &self.api()?,
                &mut to.clone(),
                images,
                pause,
                per_photo_fallback,
            )
            .await
    }

    fn api(&self) -> Result<Arc<Api>, SendError> {
        match &*self.live.borrow() {
            Link::Live(api) => Ok(Arc::clone(api)),
            Link::Permanent | Link::Offline => Err(SendError::new("Not connected")),
        }
    }

    fn active(&self) -> Option<(Arc<Core>, Arc<Api>)> {
        if let Ok(api) = self.api() {
            return Some((Arc::clone(&self.core), api));
        }
        let profile = self.core.settings.output.profile.as_deref();
        let live = self.gateway().telegram_replacement(profile)?;
        if std::ptr::eq(self, live.as_ref())
            || live.core.settings.output.profile.as_deref() != profile
        {
            return None;
        }
        Some((Arc::clone(&live.core), live.api().ok()?))
    }

    async fn ready(&self) -> Result<(Arc<Core>, Arc<Api>), SendError> {
        let mut receiver = self.live.subscribe();
        let start = Instant::now();
        let mut waiting = false;
        loop {
            let offline = matches!(*receiver.borrow_and_update(), Link::Offline);
            if let Some((core, api)) = self.active() {
                if waiting {
                    tracing::info!(target: runtime::LOG, "[Telegram] Reconnected after {:.1}s", start.elapsed().as_secs_f64());
                }
                if core.degraded.load(Ordering::Acquire) {
                    return Err(SendError {
                        is_retryable: true,
                        ..SendError::new("send_path_degraded")
                    });
                }
                return Ok((core, api));
            }
            if !offline || start.elapsed() >= Duration::from_secs(15) {
                if offline {
                    tracing::warn!(target: runtime::LOG, "[Telegram] Still not connected after 15s");
                }
                return Err(SendError {
                    is_retryable: offline,
                    ..SendError::new("Not connected")
                });
            }
            if !waiting {
                tracing::info!(target: runtime::LOG, "[Telegram] Not connected — waiting for reconnection (up to 15s)");
                waiting = true;
            }
            tokio::select! {
                _ = receiver.changed() => (),
                () = sleep(Duration::from_millis(500)) => (),
            }
        }
    }

    /// Telegram previews animate in private chats when a draft id is reused.
    #[must_use]
    pub fn supports_draft_streaming(&self, kind: ChatKind) -> bool {
        kind == ChatKind::Direct && self.api().is_ok()
    }

    /// How long a text that grows may become, if an answer of that length fits into one message.
    #[must_use]
    pub fn streaming_overflow_limit(&self) -> Option<usize> {
        self.core.output.streaming_overflow_limit()
    }

    /// Send an ephemeral preview. The gateway sends the final text separately.
    ///
    /// # Errors
    /// Returns a transport or Telegram refusal when the preview is rejected.
    pub async fn send_draft(&self, to: &Recipient, draft_id: i64, text: &str) -> SendResult {
        let api = self.api().map_err(|_| SendError::new("not_connected"))?;
        self.core.output.draft(&api, to, draft_id, text).await
    }

    /// Whether `send` puts a notice in the place of the end of this text, because it needs too many messages.
    #[must_use]
    pub fn cuts_off(text: &str) -> bool {
        outbound::cuts_off(text)
    }

    /// Resume only the unsubmitted tail of a partial delivery. An uncertain
    /// part is never retried. Returns `None` if no tail is safe to send.
    pub async fn resume_partial_send(
        &self,
        to: &Recipient,
        error: &SendError,
    ) -> Option<SendResult> {
        let api = self.api().ok()?;
        self.core.output.resume(&api, to, error).await
    }

    /// Edit with topic metadata for continuations of an oversized final.
    ///
    /// # Errors
    /// Returns an edit failure or the number of chunks delivered before a refusal.
    pub async fn edit_in_topic(
        &self,
        to: &Recipient,
        id: &str,
        text: &str,
        finalize: bool,
    ) -> SendResult {
        let (core, api) = self
            .active()
            .ok_or_else(|| SendError::new("Not connected"))?;
        core.output.edit(&api, to, id, text, finalize).await
    }

    /// Only report a deletion once Telegram confirms it. Long flood windows
    /// leave the message intact and never enqueue a delayed delete.
    pub async fn delete_message_confirmed(&self, chat: &str, id: &str) -> bool {
        let Some((core, api)) = self.active() else {
            return false;
        };
        core.output.delete(&api, chat, id, true).await
    }
}

#[async_trait]
impl Channel for TelegramChannel {
    fn platform(&self) -> Platform {
        Platform::Telegram
    }
    fn gateway(&self) -> &dyn Gateway {
        self.core.gateway.as_ref()
    }
    async fn connect(&self, is_reconnect: bool) -> Result<Connected, ConnectError> {
        self.start(is_reconnect).await
    }
    async fn disconnect(&self) {
        self.stop().await;
    }

    async fn on_processing_start(&self, event: &crate::MessageEvent) {
        self.react(event, Some("👀")).await;
    }
    async fn on_processing_complete(
        &self,
        event: &crate::MessageEvent,
        outcome: crate::ProcessingOutcome,
        _streamed_final: Option<&str>,
    ) {
        let emoji = match outcome {
            crate::ProcessingOutcome::Success => Some("👍"),
            crate::ProcessingOutcome::Failure => Some("👎"),
            crate::ProcessingOutcome::Cancelled => None,
        };
        self.react(event, emoji).await;
    }
    async fn send(&self, to: &Recipient, text: &str) -> SendResult {
        let (core, api) = self.ready().await?;
        core.output.send(&api, to, text).await
    }
    async fn send_attempt(
        &self,
        to: &Recipient,
        text: &str,
        file_attempted: &mut bool,
    ) -> SendResult {
        let (core, api) = self.ready().await?;
        core.output
            .send_attempt(&api, to, text, Some(file_attempted))
            .await
    }
    async fn resume_partial_send(&self, to: &Recipient, error: &SendError) -> Option<SendResult> {
        TelegramChannel::resume_partial_send(self, to, error).await
    }
    async fn chat_info(&self, chat_id: &str) -> ChatInfo {
        let Ok(api) = self.api() else {
            return ChatInfo::new("Unknown", ChatKind::Direct);
        };
        outbound::info(&api, chat_id).await
    }
    async fn edit_message(&self, chat_id: &str, id: &str, text: &str, is_last: bool) -> SendResult {
        self.edit_in_topic(&Recipient::chat(chat_id), id, text, is_last)
            .await
    }
    async fn delete_message(&self, chat_id: &str, id: &str) -> bool {
        let Some((core, api)) = self.active() else {
            return false;
        };
        core.output.delete(&api, chat_id, id, false).await
    }
    async fn send_typing(&self, to: &Recipient) {
        if let Ok(api) = self.api() {
            self.core.output.typing(&api, to).await;
        }
    }
    async fn send_image(&self, to: &Recipient, url: &str, caption: Option<&str>) -> SendResult {
        self.core.image(&self.api()?, to, url, caption, false).await
    }
    async fn send_animation(&self, to: &Recipient, url: &str, caption: Option<&str>) -> SendResult {
        self.core.image(&self.api()?, to, url, caption, true).await
    }
    async fn send_image_file(
        &self,
        to: &Recipient,
        path: &str,
        caption: Option<&str>,
    ) -> SendResult {
        self.core
            .file(&self.api()?, to, path, Media::Photo, None, caption)
            .await
    }
    async fn send_voice(&self, to: &Recipient, path: &str, caption: Option<&str>) -> SendResult {
        self.send_audio(to, path, caption, false).await
    }
    async fn send_audio(
        &self,
        to: &Recipient,
        path: &str,
        caption: Option<&str>,
        is_voice: bool,
    ) -> SendResult {
        let kind = if is_voice { Media::Voice } else { Media::Audio };
        self.core
            .file(&self.api()?, to, path, kind, None, caption)
            .await
    }
    async fn send_document(
        &self,
        to: &Recipient,
        path: &str,
        name: Option<&str>,
        caption: Option<&str>,
    ) -> SendResult {
        self.core
            .file(&self.api()?, to, path, Media::Document, name, caption)
            .await
    }
    async fn send_video(&self, to: &Recipient, path: &str, caption: Option<&str>) -> SendResult {
        self.core
            .file(&self.api()?, to, path, Media::Video, None, caption)
            .await
    }
    async fn send_images(&self, to: &Recipient, images: &[Image], pause: Duration) -> SendResult {
        self.send_photo_album(to, images, pause, true).await
    }
    fn has_approval_buttons(&self) -> bool {
        true
    }
    async fn send_command_approval(&self, to: &Recipient, request: &CommandApproval) -> SendResult {
        self.core.approval(&self.api()?, to, request).await
    }
    async fn send_slash_confirm(&self, to: &Recipient, request: &SlashConfirm) -> SendResult {
        let api = self.api()?;
        self.core.confirm(&api, to, request).await
    }
    async fn send_question(&self, to: &Recipient, question: &Question) -> SendResult {
        let api = self.api()?;
        self.core.question(&api, to, question).await
    }
}
