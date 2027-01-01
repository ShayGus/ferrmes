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

use std::{
    any::Any,
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
    },
    time::Duration,
};

use async_trait::async_trait;
use serde_json::Value;
use sha2::{Digest, Sha256};
use tokio::{
    sync::{Mutex, watch},
    time::{Instant, sleep},
};

use crate::python::strip;
use crate::{
    Channel, ChatInfo, ChatKind, CommandApproval, ConnectError, Connected, FileCache, Gateway,
    Image, Picker, Platform, Question, Recipient, ScopedLockOwner, SendError, SendResult,
    SlashConfirm, Streaming, TextUnit,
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
        }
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
        let live = self.gateway().replacement(profile)?;
        let live = (&*live as &dyn Any).downcast_ref::<Self>()?;
        if std::ptr::eq(self, live) || live.core.settings.output.profile.as_deref() != profile {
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
}

#[async_trait]
impl Channel for TelegramChannel {
    fn platform(&self) -> Platform {
        Platform::Telegram
    }
    fn gateway(&self) -> &dyn Gateway {
        self.core.gateway.as_ref()
    }
    fn allow_takeover(&self, replace: Box<dyn Fn(&ScopedLockOwner) -> bool + Send + Sync>) {
        self.core.settings.lock.allow_takeover(replace);
    }
    fn adopt_held_inbound(&self, previous: &dyn Channel) {
        if let Some(previous) = (previous as &dyn Any).downcast_ref::<Self>() {
            self.core.inbox.take_from(&previous.core.inbox);
        }
    }
    fn token_fingerprint(&self) -> Option<String> {
        let token = strip(&self.core.settings.token);
        if token.is_empty() {
            return None;
        }
        let digest = Sha256::digest(format!("hermes-mux:{token}"));
        Some(base16ct::lower::encode_string(&digest[..8]))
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
        let api = self.api().ok()?;
        self.core.output.resume(&api, to, error).await
    }
    fn caption_limit(&self) -> Option<usize> {
        Some(1024)
    }

    fn cuts_off(&self, text: &str) -> bool {
        outbound::cuts_off(text)
    }
    async fn send_or_update_status(&self, to: &Recipient, key: &str, text: &str) -> SendResult {
        self.update_status(to, key, text).await
    }
    fn streaming(&self) -> Streaming {
        Streaming {
            unit: TextUnit::Utf16,
            overflow_limit: self.core.output.streaming_overflow_limit(),
            can_delete: true,
            needs_last_edit: true,
            falls_back_at_flood: true,
            resends_last: true,
            ..Streaming::default()
        }
    }
    /// A draft moves in private chats only.
    fn supports_draft_streaming(&self, kind: ChatKind) -> bool {
        kind == ChatKind::Direct && self.api().is_ok()
    }
    async fn send_draft(&self, to: &Recipient, id: i64, text: &str) -> SendResult {
        let api = self.api().map_err(|_| SendError::new("not_connected"))?;
        self.core.output.draft(&api, to, id, text).await
    }
    async fn chat_info(&self, chat_id: &str) -> ChatInfo {
        let Ok(api) = self.api() else {
            return ChatInfo::new("Unknown", ChatKind::Direct);
        };
        outbound::info(&api, chat_id).await
    }
    fn can_edit(&self) -> bool {
        true
    }

    async fn edit_message(
        &self,
        to: &Recipient,
        id: &str,
        text: &str,
        is_last: bool,
    ) -> SendResult {
        let (core, api) = self
            .active()
            .ok_or_else(|| SendError::new("Not connected"))?;
        core.output.edit(&api, to, id, text, is_last).await
    }
    async fn delete_message(&self, chat_id: &str, id: &str) -> bool {
        let Some((core, api)) = self.active() else {
            return false;
        };
        core.output.delete(&api, chat_id, id, false).await
    }
    /// A long pause that Telegram wants leaves the message, and no later delete waits for its end.
    async fn delete_message_confirmed(&self, chat_id: &str, id: &str) -> bool {
        let Some((core, api)) = self.active() else {
            return false;
        };
        core.output.delete(&api, chat_id, id, true).await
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
    async fn send_choice_picker(
        &self,
        to: &Recipient,
        title: &str,
        choices: Vec<Value>,
        picker: Arc<dyn Picker>,
    ) -> SendResult {
        self.choice_card(to, title, choices, picker).await
    }
    async fn send_model_picker(
        &self,
        to: &Recipient,
        providers: Vec<Value>,
        model: &str,
        provider: &str,
        picker: Arc<dyn Picker>,
    ) -> SendResult {
        self.model_card(to, providers, model, provider, picker)
            .await
    }
    async fn send_question(&self, to: &Recipient, question: &Question) -> SendResult {
        let api = self.api()?;
        self.core.question(&api, to, question).await
    }
}
